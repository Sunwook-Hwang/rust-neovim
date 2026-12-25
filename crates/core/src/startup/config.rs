//! Startup config discovery, in the order specified by :help initialization.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{commands, diagnostics, main_retired as host};
use crate::{
    environment::{
        access::env_exists,
        stdpaths::{appname_bytes, stdpaths_get_xdg_var_bytes, user_conf_subpath_cstr},
    },
    upcalls_runtime::reovim_upcall_rt_do_source as do_source,
};
use core::ffi::CStr;
use core::ptr;
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;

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
fn visit_config_dirs<T>(
    dirs: Option<Vec<u8>>,
    mut visit: impl FnMut(&[u8], &[u8]) -> Option<T>,
) -> Option<T> {
    let dirs_bytes = dirs?;
    let app_bytes = appname_bytes(false);
    dirs_bytes
        .split(|&byte| byte == b':')
        .take_while(|dir| !dir.is_empty())
        .find_map(|dir| visit(dir, &app_bytes))
}

fn do_system_initialization() {
    let dirs = host::startup_config_dirs();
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
    path: Vec<u8>,
}

impl InitCandidate {
    fn as_cstr(&self) -> Option<&CStr> {
        CStr::from_bytes_until_nul(&self.path).ok()
    }
}

#[cfg(unix)]
fn path_exists(path: &CStr) -> bool {
    std::path::Path::new(std::ffi::OsStr::from_bytes(path.to_bytes())).exists()
}

#[cfg(not(unix))]
fn path_exists(path: &CStr) -> bool {
    crate::filesystem::os_path_exists(path)
}

fn exrc_enabled() -> bool {
    reovim_base::option_values::EXRC.get()
}

fn load_user_config(candidates: [InitCandidate; 2]) -> Option<bool> {
    for idx in 0..candidates.len() {
        let kind = candidates[idx].kind;
        let Some(path_cstr) = candidates[idx].as_cstr() else {
            continue;
        };
        let exists = path_exists(path_cstr);
        let should_source = match kind {
            InitKind::Vim => true,
            InitKind::Lua => exists,
        };
        if !should_source {
            continue;
        }
        if source(path_cstr, true) {
            for other in &candidates[idx + 1..] {
                if let Some(other_cstr) = other.as_cstr()
                    && path_exists(other_cstr)
                {
                    host::startup_conflict(path_cstr, other_cstr);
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
    if env_exists(c"NVIM_APPNAME", true) {
        return;
    }
    let rvim_dir = user_conf_subpath_cstr(c"");
    let Some(rvim_cstr) = CStr::from_bytes_until_nul(&rvim_dir).ok() else {
        return;
    };
    if path_exists(rvim_cstr) {
        return;
    }
    let Some(xdg_bytes) = stdpaths_get_xdg_var_bytes(0) else {
        return;
    };
    if xdg_bytes.is_empty() {
        return;
    }
    let has_nvim_init = InitKind::ORDER.iter().any(|kind| {
        let path = config_name(&xdg_bytes, b"nvim", host::PATHSEP, kind.filename(), false);
        CStr::from_bytes_until_nul(&path)
            .ok()
            .is_some_and(path_exists)
    });
    if !has_nvim_init {
        return;
    }
    let msg = b"rvim: ~/.config/rvim not found; ~/.config/nvim exists. Use NVIM_APPNAME=nvim, or: ln -s ~/.config/nvim ~/.config/rvim";
    let _ = crate::message::smsg_bytes(0, msg);
}

fn do_user_initialization() -> bool {
    let initial = exrc_enabled();
    if commands::execute_env(c"VIMINIT") == 1 {
        return exrc_enabled();
    }
    let user_candidates = InitKind::ORDER.map(|kind| InitCandidate {
        kind,
        path: user_conf_subpath_cstr(kind.filename()),
    });
    if let Some(exrc) = load_user_config(user_candidates) {
        return exrc;
    }
    let dirs = host::startup_config_dirs();
    if let Some(exrc) = visit_config_dirs(dirs, |dir, app| {
        let dir_candidates = InitKind::ORDER.map(|kind| InitCandidate {
            kind,
            path: config_name(dir, app, host::PATHSEP, kind.filename(), false),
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

pub(super) fn source_startup_scripts(use_vimrc: Option<&CStr>) {
    if let Some(vimrc_cstr) = use_vimrc {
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
