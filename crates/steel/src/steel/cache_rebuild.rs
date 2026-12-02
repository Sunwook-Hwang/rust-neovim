//! Rebuild the Steel startup cache in a low-priority `--build-cache` child after a config file
//! is written, so the next launch finds it warm instead of compiling.

use std::cell::RefCell;
use std::ffi::{CStr, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const LOW_PRIORITY: i32 = 19;

#[derive(Debug, PartialEq, Eq)]
enum RebuildTiming {
    /// A spare core: rebuild beside the editor right away.
    Now,
    /// One core: a rebuild would compete with typing, so it waits until the editor exits.
    AtExit,
}

fn rebuild_timing(cpus: usize) -> RebuildTiming {
    if cpus <= 1 {
        RebuildTiming::AtExit
    } else {
        RebuildTiming::Now
    }
}

#[derive(Default)]
struct Rebuild {
    child: Option<Child>,
    at_exit: bool,
}

thread_local! {
    static REBUILD: RefCell<Rebuild> = RefCell::default();
}

/// `BufWritePost` hook: schedule a cache rebuild when `path` is a Steel file of the config.
pub(crate) fn config_written(path: &Path) {
    // SAFETY: `starting` is an editor global read on the editor thread.
    let starting = unsafe { *(&raw const crate::startup::globals_retired::starting).cast::<i32>() };
    if starting != 0
        || crate::startup::build_cache_mode()
        || !crate::runtime::steel_loader::is_steel_startup_mode()
        || path.extension() != Some(OsStr::new("scm"))
        || !is_in_config_dir(path)
    {
        return;
    }
    REBUILD.with_borrow_mut(|rebuild| {
        match rebuild_timing(super::config_cache::available_cpus()) {
            RebuildTiming::AtExit => rebuild.at_exit = true,
            RebuildTiming::Now => {
                // A rebuild of the previous contents is stale now; its writes are atomic.
                if let Some(mut old) = rebuild.child.take()
                    && old.try_wait().ok().flatten().is_none()
                {
                    let _ = old.kill();
                    let _ = old.wait();
                }
                rebuild.child = spawn();
            }
        }
    });
}

/// Start the rebuild that a one-core session deferred, without waiting for it.
pub(crate) fn spawn_deferred_at_exit() {
    if REBUILD.with_borrow_mut(|rebuild| std::mem::take(&mut rebuild.at_exit)) {
        let _ = spawn();
    }
}

fn is_in_config_dir(path: &Path) -> bool {
    let Some(config) = config_dir() else {
        return false;
    };
    match (path.canonicalize(), config.canonicalize()) {
        (Ok(file), Ok(dir)) => file.starts_with(dir),
        _ => false,
    }
}

fn config_dir() -> Option<PathBuf> {
    // SAFETY: called on the editor thread; the helper returns an owned NUL-terminated path
    // that is copied before it is freed with xfree.
    unsafe {
        let raw =
            crate::environment::stdpaths::stdpaths_user_conf_subpath(c"init.scm".as_ptr().cast());
        if raw.is_null() {
            return None;
        }
        let init = PathBuf::from(OsStr::from_bytes(CStr::from_ptr(raw.cast()).to_bytes()));
        crate::allocation::xfree(raw.cast());
        init.parent().map(Path::to_path_buf)
    }
}

/// A failed spawn or a cache dir the child cannot write is skipped: the next launch compiles.
fn spawn() -> Option<Child> {
    let child = Command::new(std::env::current_exe().ok()?)
        .arg("--build-cache")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    crate::runtime_rs::uv::native::os::uv_os_setpriority(child.id() as i32, LOW_PRIORITY);
    Some(child)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_cpu_defers_the_rebuild_to_exit() {
        assert_eq!(rebuild_timing(1), RebuildTiming::AtExit);
        assert_eq!(rebuild_timing(2), RebuildTiming::Now);
        assert_eq!(rebuild_timing(10), RebuildTiming::Now);
    }
}
