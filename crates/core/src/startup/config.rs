//! Startup config discovery, in the order specified by :help initialization.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{commands, diagnostics, globals_retired, main_retired as host, params::StartupParams};
use crate::{
    allocation::xfree,
    environment::stdpaths::{get_appname, stdpaths_user_conf_subpath},
    filesystem::os_path_exists,
    upcalls_runtime::reovim_upcall_rt_do_source as do_source,
};
use core::ffi::{CStr, c_char};
use core::{ptr, slice};

struct OwnedPath(*mut c_char);

impl Drop for OwnedPath {
    fn drop(&mut self) {
        // SAFETY: `self.0` was allocated by `xmalloc` (or is NULL, which `xfree` ignores).
        unsafe { xfree(self.0.cast()) }
    }
}

enum ConfigPath {
    CAlloc(OwnedPath),
    Bytes(Vec<u8>),
}

impl ConfigPath {
    fn as_ptr(&self) -> *const c_char {
        match self {
            Self::CAlloc(owned) => owned.0.cast_const(),
            Self::Bytes(buf) => buf.as_ptr().cast(),
        }
    }

    fn as_mut_ptr(&mut self) -> *mut c_char {
        match self {
            Self::CAlloc(owned) => owned.0,
            Self::Bytes(buf) => buf.as_mut_ptr().cast(),
        }
    }
}

unsafe fn source(path: *const c_char, vimrc: bool) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated path C string on the main thread.
    unsafe {
        do_source(
            path.cast_mut().cast(),
            vimrc,
            i32::from(vimrc),
            ptr::null_mut(),
        ) != 0
    }
}

fn config_name(dir: &[u8], app: &[u8], separator: u8, file: &CStr, system: bool) -> Vec<u8> {
    let prefix_sep = !system || dir.last() != Some(&separator);
    let file = file.to_bytes_with_nul();
    let mut path =
        Vec::with_capacity(dir.len() + usize::from(prefix_sep) + app.len() + 1 + file.len());
    path.extend_from_slice(dir);
    if prefix_sep {
        path.push(separator);
    }
    path.extend_from_slice(app);
    path.push(separator);
    path.extend_from_slice(file);
    path
}

// vim_env_iter(':', ...) and the startup callers stop at the first empty entry.
// get_appname returns shared NameBuff. Preserve the native cached length and
// obtain a fresh view of its contents after each invocation of editor code.
unsafe fn visit_config_dirs<T>(
    dirs: OwnedPath,
    mut visit: impl FnMut(&[u8], *const u8, usize) -> Option<T>,
) -> Option<T> {
    if dirs.0.is_null() {
        return None;
    }
    // SAFETY: `dirs.0` is non-null NUL-terminated; `get_appname` returns valid NUL-terminated `NameBuff`.
    unsafe {
        let app = get_appname(false);
        let app_len = CStr::from_ptr(app.cast()).to_bytes().len();
        CStr::from_ptr(dirs.0)
            .to_bytes()
            .split(|&byte| byte == b':')
            .take_while(|dir| !dir.is_empty())
            .find_map(|dir| visit(dir, app, app_len))
    }
}

fn do_system_initialization() {
    // SAFETY: Main-thread startup system config discovery with valid `OwnedPath` and `appname`.
    unsafe {
        let dirs = host::startup_config_dirs();
        let loaded = visit_config_dirs(OwnedPath(dirs), |dir, app, len| {
            let path = config_name(
                dir,
                slice::from_raw_parts(app, len),
                host::PATHSEP,
                c"sysinit.vim",
                true,
            );
            source(path.as_ptr().cast(), false).then_some(())
        });
        if loaded.is_none() {
            source(c"$VIM/sysinit.vim".as_ptr(), false);
        }
    }
}

// A successful source may change 'exrc'; sample it only after that call.
#[derive(Copy, Clone, Eq, PartialEq)]
enum InitKind {
    Lua,
    Vim,
}

impl InitKind {
    const ORDER: [Self; 2] = [Self::Lua, Self::Vim];

    const fn filename(self) -> &'static CStr {
        match self {
            Self::Lua => c"init.lua",
            Self::Vim => c"init.vim",
        }
    }
}

struct InitCandidate {
    kind: InitKind,
    path: ConfigPath,
}

fn load_user_config(mut candidates: [InitCandidate; 2]) -> Option<bool> {
    // SAFETY: Each candidate path is an owned NUL-terminated C string; reads `p_exrc` on main thread.
    unsafe {
        for idx in 0..candidates.len() {
            let kind = candidates[idx].kind;
            let path_ptr = candidates[idx].path.as_ptr();
            let exists = os_path_exists(path_ptr.cast());
            let should_source = match kind {
                InitKind::Vim => true,
                InitKind::Lua => exists,
            };
            if !should_source {
                continue;
            }
            if source(path_ptr, true) {
                for other in &candidates[idx + 1..] {
                    if os_path_exists(other.path.as_ptr().cast()) {
                        host::startup_conflict(path_ptr, other.path.as_ptr());
                    }
                }
                let exrc = *globals_retired::p_exrc.get().cast_const().cast::<i32>() != 0;
                return Some(match kind {
                    InitKind::Vim => {
                        exrc && !host::startup_same_vimrc(candidates[idx].path.as_mut_ptr())
                    }
                    InitKind::Lua => exrc,
                });
            }
        }
        None
    }
}

/// Emit a one-line migration hint when `NVIM_APPNAME` is unset, `~/.config/rvim` is absent,
/// and `~/.config/nvim/init.{lua,vim}` exists.
fn maybe_emit_rvim_migration_hint() {
    // SAFETY: Called only from `do_user_initialization` on the main thread after startup
    // initialization. All C string literals are NUL-terminated; `OwnedPath` frees returned
    // heap pointers via `xfree` on drop; `xdg.0` is null-checked before `CStr::from_ptr`;
    // `os_path_exists` and `smsg_bytes` accept valid NUL-terminated / byte-slice inputs.
    unsafe {
        if !crate::environment::access::reovim_os_getenv_noalloc(c"NVIM_APPNAME".as_ptr().cast())
            .is_null()
        {
            return;
        }
        let rvim_dir = OwnedPath(stdpaths_user_conf_subpath(c"".as_ptr().cast()).cast());
        if rvim_dir.0.is_null() || os_path_exists(rvim_dir.0.cast()) {
            return;
        }
        let xdg = OwnedPath(crate::environment::stdpaths::reovim_stdpaths_get_xdg_var(0).cast());
        if xdg.0.is_null() {
            return;
        }
        let xdg_bytes = CStr::from_ptr(xdg.0).to_bytes();
        if xdg_bytes.is_empty() {
            return;
        }
        let has_nvim_init = InitKind::ORDER.iter().any(|kind| {
            let path = config_name(xdg_bytes, b"nvim", host::PATHSEP, kind.filename(), false);
            os_path_exists(path.as_ptr())
        });
        if !has_nvim_init {
            return;
        }
        let msg = b"rvim: ~/.config/rvim not found; ~/.config/nvim exists. Use NVIM_APPNAME=nvim, or: ln -s ~/.config/nvim ~/.config/rvim";
        let _ = crate::message::smsg_bytes(0, msg);
    }
}

fn do_user_initialization() -> bool {
    // SAFETY: Runs on the main thread during startup; `p_exrc`, stdpaths, and `OwnedPath` are valid.
    unsafe {
        let initial = *globals_retired::p_exrc.get().cast_const().cast::<i32>() != 0;
        if commands::execute_env(c"VIMINIT") == 1 {
            return *globals_retired::p_exrc.get().cast_const().cast::<i32>() != 0;
        }
        let user_candidates = InitKind::ORDER.map(|kind| InitCandidate {
            kind,
            path: ConfigPath::CAlloc(OwnedPath(
                stdpaths_user_conf_subpath(kind.filename().as_ptr().cast()).cast(),
            )),
        });
        if let Some(exrc) = load_user_config(user_candidates) {
            return exrc;
        }
        let dirs = OwnedPath(host::startup_config_dirs());
        if let Some(exrc) = visit_config_dirs(dirs, |dir, app, len| {
            let app = slice::from_raw_parts(app, len);
            let dir_candidates = InitKind::ORDER.map(|kind| InitCandidate {
                kind,
                path: ConfigPath::Bytes(config_name(
                    dir,
                    app,
                    host::PATHSEP,
                    kind.filename(),
                    false,
                )),
            });
            load_user_config(dir_candidates)
        }) {
            return exrc;
        }
        if commands::execute_env(c"EXINIT") == 1 {
            *globals_retired::p_exrc.get().cast_const().cast::<i32>() != 0
        } else {
            maybe_emit_rvim_migration_hint();
            initial
        }
    }
}

pub(super) unsafe fn source_startup_scripts(params: &StartupParams) {
    // SAFETY: Caller passes a valid `StartupParams` whose `use_vimrc` is NULL or a valid C string.
    unsafe {
        let vimrc = params.use_vimrc;
        if !vimrc.is_null() {
            let vimrc_bytes = CStr::from_ptr(vimrc).to_bytes();
            if !matches!(vimrc_bytes, b"NONE" | b"NORC") && !source(vimrc, false) {
                host::startup_unreadable(vimrc);
            }
        } else if !reovim_base::editor_globals::silent_mode() {
            do_system_initialization();
            if do_user_initialization() {
                diagnostics::do_exrc_initialization();
            }
        }
        host::startup_time_msg(c"sourcing vimrc file(s)");
    }
}

#[cfg(test)]
mod tests {
    use super::config_name;

    #[test]
    fn config_name_builds_nul_terminated_user_and_system_paths() {
        assert_eq!(
            config_name(b"/etc/xdg", b"nvim", b'/', c"sysinit.vim", true),
            b"/etc/xdg/nvim/sysinit.vim\0"
        );
        assert_eq!(
            config_name(b"/etc/xdg/", b"nvim", b'/', c"sysinit.vim", true),
            b"/etc/xdg/nvim/sysinit.vim\0"
        );
        assert_eq!(
            config_name(b"/home/u/.config", b"rvim", b'/', c"init.lua", false),
            b"/home/u/.config/rvim/init.lua\0"
        );
    }
}
