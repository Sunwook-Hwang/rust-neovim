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
unsafe fn load_user_config(lua: OwnedPath, vim: OwnedPath) -> Option<bool> {
    unsafe {
        if os_path_exists(lua.0.cast()) && source(lua.0, true) {
            if os_path_exists(vim.0.cast()) {
                host::startup_conflict(lua.0, vim.0);
            }
            return Some(*(&raw const globals_retired::p_exrc).cast::<i32>() != 0);
        }
        drop(lua);
        if source(vim.0, true) {
            return Some(
                *(&raw const globals_retired::p_exrc).cast::<i32>() != 0
                    && !host::startup_same_vimrc(vim.0),
            );
        }
        None
    }
}

unsafe fn do_user_initialization() -> bool {
    unsafe {
        let initial = *(&raw const globals_retired::p_exrc).cast::<i32>() != 0;
        if commands::execute_env(c"VIMINIT".as_ptr()) == 1 {
            return *(&raw const globals_retired::p_exrc).cast::<i32>() != 0;
        }
        let lua = OwnedPath(stdpaths_user_conf_subpath(c"init.lua".as_ptr().cast()).cast());
        let vim = OwnedPath(stdpaths_user_conf_subpath(c"init.vim".as_ptr().cast()).cast());
        if let Some(exrc) = load_user_config(lua, vim) {
            return exrc;
        }
        let dirs = OwnedPath(host::startup_config_dirs());
        if let Some(exrc) = visit_config_dirs(dirs, |dir, app, len| {
            let app = slice::from_raw_parts(app, len);
            let lua = config_name(dir, app, host::PATHSEP, c"init.lua", false);
            let vim = config_name(dir, app, host::PATHSEP, c"init.vim", false);
            load_user_config(lua, vim)
        }) {
            return exrc;
        }
        if commands::execute_env(c"EXINIT".as_ptr()) == 1 {
            *(&raw const globals_retired::p_exrc).cast::<i32>() != 0
        } else {
            initial
        }
    }
}

pub(super) unsafe fn source_startup_scripts(params: *const StartupParams) {
    unsafe {
        let vimrc = (*params).use_vimrc;
        if !vimrc.is_null() {
            if !matches!(CStr::from_ptr(vimrc).to_bytes(), b"NONE" | b"NORC")
                && !source(vimrc, false)
            {
                host::startup_unreadable(vimrc);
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
