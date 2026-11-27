//! Startup config discovery, in the order specified by :help initialization.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{commands, diagnostics, globals_retired, main_retired as host, params::StartupParams};
use crate::{
    allocation::{xfree, xmalloc},
    environment::stdpaths::{get_appname, stdpaths_user_conf_subpath},
    filesystem::os_path_exists,
    runtime::commands::do_source,
};
use core::ffi::{CStr, c_char};
use core::{ptr, slice};

struct OwnedPath(*mut c_char);

impl Drop for OwnedPath {
    fn drop(&mut self) {
        unsafe { xfree(self.0.cast()) }
    }
}

fn source(path: *const c_char, vimrc: bool) -> bool {
    unsafe {
        do_source(
            path.cast_mut().cast(),
            vimrc,
            i32::from(vimrc),
            ptr::null_mut(),
        ) != 0
    }
}

fn config_name(dir: &[u8], app: &[u8], separator: u8, file: &CStr, system: bool) -> OwnedPath {
    let prefix_sep = !system || dir.last() != Some(&separator);
    let file = file.to_bytes_with_nul();
    let len = dir.len() + usize::from(prefix_sep) + app.len() + 1 + file.len();
    unsafe {
        let path = OwnedPath(xmalloc(len).cast());
        let mut dest = path.0.cast::<u8>();
        for part in [
            dir,
            if prefix_sep {
                slice::from_ref(&separator)
            } else {
                &[]
            },
            app,
            slice::from_ref(&separator),
            file,
        ] {
            ptr::copy_nonoverlapping(part.as_ptr(), dest, part.len());
            dest = dest.add(part.len());
        }
        path
    }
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

unsafe fn do_system_initialization() {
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
            source(path.0, false).then_some(())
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
    Scm,
    Vim,
}

impl InitKind {
    const ORDER: [Self; 3] = [Self::Lua, Self::Scm, Self::Vim];

    const fn filename(self) -> &'static CStr {
        match self {
            Self::Lua => c"init.lua",
            Self::Scm => c"init.scm",
            Self::Vim => c"init.vim",
        }
    }
}

struct InitCandidate {
    kind: InitKind,
    path: OwnedPath,
}

unsafe fn load_user_config(candidates: [InitCandidate; 3]) -> Option<bool> {
    unsafe {
        for (idx, candidate) in candidates.iter().enumerate() {
            let exists = os_path_exists(candidate.path.0.cast());
            let should_source = match candidate.kind {
                InitKind::Vim => true,
                InitKind::Lua | InitKind::Scm => exists,
            };
            if !should_source {
                continue;
            }
            let loaded = {
                #[cfg(feature = "steel")]
                let _cache =
                    (candidate.kind == InitKind::Scm).then(crate::steel::startup_cache_scope);
                if candidate.kind == InitKind::Scm {
                    crate::runtime::steel_loader::set_steel_startup_mode(true);
                }
                let ok = source(candidate.path.0, true);
                if candidate.kind == InitKind::Scm && !ok {
                    crate::runtime::steel_loader::set_steel_startup_mode(false);
                }
                ok
            };
            if loaded {
                for other in &candidates[idx + 1..] {
                    if os_path_exists(other.path.0.cast()) {
                        host::startup_conflict(candidate.path.0, other.path.0);
                    }
                }
                let exrc = *(&raw const globals_retired::p_exrc).cast::<i32>() != 0;
                return Some(match candidate.kind {
                    InitKind::Vim => exrc && !host::startup_same_vimrc(candidate.path.0),
                    InitKind::Lua | InitKind::Scm => exrc,
                });
            }
        }
        None
    }
}

/// Emit a one-line migration hint when `NVIM_APPNAME` is unset, `~/.config/rvim` is absent,
/// and `~/.config/nvim/init.{lua,scm,vim}` exists.
///
/// # Safety
/// Must be called on the main editor thread after stdpaths and message globals are initialized.
unsafe fn maybe_emit_rvim_migration_hint() {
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
            os_path_exists(path.0.cast())
        });
        if !has_nvim_init {
            return;
        }
        let msg = b"rvim: ~/.config/rvim not found; ~/.config/nvim exists. Use NVIM_APPNAME=nvim, or: ln -s ~/.config/nvim ~/.config/rvim";
        let _ = crate::message::smsg_bytes(0, msg);
    }
}

unsafe fn do_user_initialization() -> bool {
    unsafe {
        let initial = *(&raw const globals_retired::p_exrc).cast::<i32>() != 0;
        if commands::execute_env(c"VIMINIT".as_ptr()) == 1 {
            return *(&raw const globals_retired::p_exrc).cast::<i32>() != 0;
        }
        let user_candidates = InitKind::ORDER.map(|kind| InitCandidate {
            kind,
            path: OwnedPath(stdpaths_user_conf_subpath(kind.filename().as_ptr().cast()).cast()),
        });
        if let Some(exrc) = load_user_config(user_candidates) {
            return exrc;
        }
        let dirs = OwnedPath(host::startup_config_dirs());
        if let Some(exrc) = visit_config_dirs(dirs, |dir, app, len| {
            let app = slice::from_raw_parts(app, len);
            let dir_candidates = InitKind::ORDER.map(|kind| InitCandidate {
                kind,
                path: config_name(dir, app, host::PATHSEP, kind.filename(), false),
            });
            load_user_config(dir_candidates)
        }) {
            return exrc;
        }
        if commands::execute_env(c"EXINIT".as_ptr()) == 1 {
            *(&raw const globals_retired::p_exrc).cast::<i32>() != 0
        } else {
            maybe_emit_rvim_migration_hint();
            initial
        }
    }
}

/// Returns `true` when startup will run in Steel mode (`.scm` init script or
/// default `rvim` appname without an `init.lua`/`init.vim`/`VIMINIT` override).
///
/// Must have no editor side effects so it can be consulted before
/// `nlua_init_defaults()` runs.
#[cfg(feature = "steel")]
pub(crate) unsafe fn is_steel_startup(params: *const StartupParams) -> bool {
    // SAFETY: Caller invokes during main-thread startup after stdpaths are ready.
    // Every `OwnedPath` frees its heap allocation on drop; pointers are null-checked.
    unsafe {
        let app_is_nvim = || {
            let app = get_appname(false);
            !app.is_null() && CStr::from_ptr(app.cast()).to_bytes() == b"nvim"
        };
        let vimrc = (*params).use_vimrc;
        if !vimrc.is_null() {
            let bytes = CStr::from_ptr(vimrc).to_bytes();
            if bytes.ends_with(b".scm") {
                return true;
            }
            if matches!(bytes, b"NONE" | b"NORC") {
                return !app_is_nvim();
            }
            return false;
        }
        let env_nonempty = |name: &CStr| {
            let val = crate::environment::access::reovim_os_getenv_noalloc(name.as_ptr().cast());
            !val.is_null() && *val != 0
        };
        if env_nonempty(c"VIMINIT") {
            return false;
        }
        for kind in InitKind::ORDER {
            let path =
                OwnedPath(stdpaths_user_conf_subpath(kind.filename().as_ptr().cast()).cast());
            if !path.0.is_null() && os_path_exists(path.0.cast()) {
                return kind == InitKind::Scm;
            }
        }
        let dirs = OwnedPath(host::startup_config_dirs());
        if let Some(kind) = visit_config_dirs(dirs, |dir, app, len| {
            let app = slice::from_raw_parts(app, len);
            InitKind::ORDER.into_iter().find(|&kind| {
                let path = config_name(dir, app, host::PATHSEP, kind.filename(), false);
                !path.0.is_null() && os_path_exists(path.0.cast())
            })
        }) {
            return kind == InitKind::Scm;
        }
        if env_nonempty(c"EXINIT") {
            return false;
        }
        !app_is_nvim()
    }
}

pub(super) unsafe fn source_startup_scripts(params: *const StartupParams) {
    unsafe {
        let vimrc = (*params).use_vimrc;
        if !vimrc.is_null() {
            let vimrc_bytes = CStr::from_ptr(vimrc).to_bytes();
            if !matches!(vimrc_bytes, b"NONE" | b"NORC") {
                let is_scm = vimrc_bytes.ends_with(b".scm");
                if is_scm {
                    crate::runtime::steel_loader::set_steel_startup_mode(true);
                }
                if !source(vimrc, false) {
                    if is_scm {
                        crate::runtime::steel_loader::set_steel_startup_mode(false);
                    }
                    host::startup_unreadable(vimrc);
                }
            }
        } else if !*(&raw const globals_retired::silent_mode).cast::<bool>() {
            do_system_initialization();
            if do_user_initialization() {
                diagnostics::do_exrc_initialization();
            }
        }
        host::startup_time_msg(c"sourcing vimrc file(s)".as_ptr());
    }
}
