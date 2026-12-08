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

impl OwnedPath {
    fn as_cstr(&self) -> Option<&CStr> {
        if self.0.is_null() {
            return None;
        }
        // SAFETY: `OwnedPath` owns a heap-allocated NUL-terminated C string until `Drop`.
        Some(unsafe { CStr::from_ptr(self.0) })
    }
}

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
    fn as_cstr(&self) -> Option<&CStr> {
        match self {
            Self::CAlloc(owned) => owned.as_cstr(),
            Self::Bytes(buf) => CStr::from_bytes_until_nul(buf).ok(),
        }
    }
}

fn source(path: &CStr, vimrc: bool) -> bool {
    // SAFETY: `path` is a valid NUL-terminated C string on the main thread.
    unsafe {
        do_source(
            path.as_ptr().cast_mut().cast(),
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
fn visit_config_dirs<T>(
    dirs: OwnedPath,
    mut visit: impl FnMut(&[u8], &[u8]) -> Option<T>,
) -> Option<T> {
    let dirs_cstr = dirs.as_cstr()?;
    // SAFETY: Main-thread startup `get_appname(false)` returns valid NUL-terminated `NameBuff`.
    let (app, app_len) = unsafe {
        let app = get_appname(false);
        (app, CStr::from_ptr(app.cast()).to_bytes().len())
    };
    dirs_cstr
        .to_bytes()
        .split(|&byte| byte == b':')
        .take_while(|dir| !dir.is_empty())
        .find_map(|dir| {
            // SAFETY: `app` points to static `NameBuff` which stays valid for at least `app_len` bytes.
            let app_slice = unsafe { slice::from_raw_parts(app, app_len) };
            visit(dir, app_slice)
        })
}

fn do_system_initialization() {
    let dirs = OwnedPath(host::startup_config_dirs());
    let loaded = visit_config_dirs(dirs, |dir, app| {
        let path = config_name(dir, app, host::PATHSEP, c"sysinit.vim", true);
        let path_cstr = CStr::from_bytes_until_nul(&path).ok()?;
        source(path_cstr, false).then_some(())
    });
    if loaded.is_none() {
        source(c"$VIM/sysinit.vim", false);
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

fn exrc_enabled() -> bool {
    // SAFETY: Main-thread read of global `p_exrc` option.
    unsafe { *globals_retired::p_exrc.get().cast_const().cast::<i32>() != 0 }
}

fn load_user_config(candidates: [InitCandidate; 2]) -> Option<bool> {
    for idx in 0..candidates.len() {
        let kind = candidates[idx].kind;
        let Some(path_cstr) = candidates[idx].path.as_cstr() else {
            continue;
        };
        // SAFETY: `path_cstr` is a valid NUL-terminated path string.
        let exists = unsafe { os_path_exists(path_cstr.as_ptr().cast()) };
        let should_source = match kind {
            InitKind::Vim => true,
            InitKind::Lua => exists,
        };
        if !should_source {
            continue;
        }
        if source(path_cstr, true) {
            for other in &candidates[idx + 1..] {
                if let Some(other_cstr) = other.path.as_cstr() {
                    // SAFETY: `other_cstr` is a valid NUL-terminated path string.
                    if unsafe { os_path_exists(other_cstr.as_ptr().cast()) } {
                        host::startup_conflict(path_cstr, other_cstr);
                    }
                }
            }
            let exrc = exrc_enabled();
            return Some(match kind {
                InitKind::Vim => exrc && !host::startup_same_vimrc(path_cstr),
                InitKind::Lua => exrc,
            });
        }
    }
    None
}

/// Emit a one-line migration hint when `NVIM_APPNAME` is unset, `~/.config/rvim` is absent,
/// and `~/.config/nvim/init.{lua,vim}` exists.
fn maybe_emit_rvim_migration_hint() {
    // SAFETY: `NVIM_APPNAME` is a static NUL-terminated C string literal.
    if !unsafe {
        crate::environment::access::reovim_os_getenv_noalloc(c"NVIM_APPNAME".as_ptr().cast())
    }
    .is_null()
    {
        return;
    }
    // SAFETY: Static NUL-terminated empty subpath on the main thread.
    let rvim_dir = OwnedPath(unsafe { stdpaths_user_conf_subpath(c"".as_ptr().cast()).cast() });
    let Some(rvim_cstr) = rvim_dir.as_cstr() else {
        return;
    };
    // SAFETY: `rvim_cstr` is a valid NUL-terminated path string.
    if unsafe { os_path_exists(rvim_cstr.as_ptr().cast()) } {
        return;
    }
    // SAFETY: Main-thread startup query for XDG config directory.
    let xdg =
        OwnedPath(unsafe { crate::environment::stdpaths::reovim_stdpaths_get_xdg_var(0).cast() });
    let Some(xdg_bytes) = xdg.as_cstr().map(CStr::to_bytes) else {
        return;
    };
    if xdg_bytes.is_empty() {
        return;
    }
    let has_nvim_init = InitKind::ORDER.iter().any(|kind| {
        let path = config_name(xdg_bytes, b"nvim", host::PATHSEP, kind.filename(), false);
        // SAFETY: `config_name` always appends a trailing NUL byte.
        unsafe { os_path_exists(path.as_ptr()) }
    });
    if !has_nvim_init {
        return;
    }
    let msg = b"rvim: ~/.config/rvim not found; ~/.config/nvim exists. Use NVIM_APPNAME=nvim, or: ln -s ~/.config/nvim ~/.config/rvim";
    // SAFETY: `msg` is a valid UTF-8 byte slice on the main thread.
    let _ = unsafe { crate::message::smsg_bytes(0, msg) };
}

fn do_user_initialization() -> bool {
    let initial = exrc_enabled();
    if commands::execute_env(c"VIMINIT") == 1 {
        return exrc_enabled();
    }
    let user_candidates = InitKind::ORDER.map(|kind| InitCandidate {
        kind,
        // SAFETY: `kind.filename()` is a static NUL-terminated C string literal.
        path: ConfigPath::CAlloc(OwnedPath(unsafe {
            stdpaths_user_conf_subpath(kind.filename().as_ptr().cast()).cast()
        })),
    });
    if let Some(exrc) = load_user_config(user_candidates) {
        return exrc;
    }
    let dirs = OwnedPath(host::startup_config_dirs());
    if let Some(exrc) = visit_config_dirs(dirs, |dir, app| {
        let dir_candidates = InitKind::ORDER.map(|kind| InitCandidate {
            kind,
            path: ConfigPath::Bytes(config_name(dir, app, host::PATHSEP, kind.filename(), false)),
        });
        load_user_config(dir_candidates)
    }) {
        return exrc;
    }
    if commands::execute_env(c"EXINIT") == 1 {
        exrc_enabled()
    } else {
        maybe_emit_rvim_migration_hint();
        initial
    }
}

pub(super) fn source_startup_scripts(params: &StartupParams) {
    let vimrc = params.use_vimrc;
    if !vimrc.is_null() {
        // SAFETY: Non-null `params.use_vimrc` is a valid NUL-terminated C string from CLI scanning.
        let vimrc_cstr = unsafe { CStr::from_ptr(vimrc) };
        let vimrc_bytes = vimrc_cstr.to_bytes();
        if !matches!(vimrc_bytes, b"NONE" | b"NORC") && !source(vimrc_cstr, false) {
            host::startup_unreadable(vimrc_cstr);
        }
    } else if !reovim_base::editor_globals::silent_mode() {
        do_system_initialization();
        if do_user_initialization() {
            diagnostics::do_exrc_initialization();
        }
    }
    host::startup_time_msg(c"sourcing vimrc file(s)");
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
