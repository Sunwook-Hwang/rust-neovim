//! Startup config discovery, in the order specified by :help initialization.
use core::ffi::{CStr, c_char, c_int, c_void};
use core::{ptr, slice};

unsafe extern "C" {
    fn get_appname(namelike: bool) -> *const c_char;
    fn stdpaths_user_conf_subpath(name: *const c_char) -> *mut c_char;
    fn xmalloc(size: usize) -> *mut c_void;
    fn xfree(address: *mut c_void);
    fn os_path_exists(path: *const c_char) -> bool;
    fn do_source(path: *mut u8, check_other: bool, is_vimrc: c_int, sid: *mut c_int) -> c_int;
}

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
        let app_len = CStr::from_ptr(app).to_bytes().len();
        CStr::from_ptr(dirs.0)
            .to_bytes()
            .split(|&byte| byte == b':')
            .take_while(|dir| !dir.is_empty())
            .find_map(|dir| visit(dir, app.cast(), app_len))
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_do_system_initialization(
    dirs: *mut c_char,
    separator: u8,
    fallback: *const c_char,
) {
    unsafe {
        let loaded = visit_config_dirs(OwnedPath(dirs), |dir, app, len| {
            let path = config_name(
                dir,
                slice::from_raw_parts(app, len),
                separator,
                c"sysinit.vim",
                true,
            );
            source(path.0, false).then_some(())
        });
        if loaded.is_none() && !fallback.is_null() {
            source(fallback, false);
        }
    }
}

#[repr(C)]
struct UserConfig {
    config_dirs: extern "C" fn() -> *mut c_char,
    execute_env: extern "C" fn(*const c_char) -> c_int,
    conflict: extern "C" fn(*const c_char, *const c_char),
    same_vimrc: extern "C" fn(*const c_char) -> bool,
    exrc: *const c_int,
    separator: u8,
}

impl UserConfig {
    // A successful source may change 'exrc'; sample it only after that call.
    unsafe fn load(&self, lua: OwnedPath, vim: OwnedPath) -> Option<bool> {
        unsafe {
            if os_path_exists(lua.0) && source(lua.0, true) {
                if os_path_exists(vim.0) {
                    (self.conflict)(lua.0, vim.0);
                }
                return Some(*self.exrc != 0);
            }
            drop(lua);
            if source(vim.0, true) {
                return Some(*self.exrc != 0 && !(self.same_vimrc)(vim.0));
            }
            None
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_do_user_initialization(host: *const UserConfig) -> bool {
    unsafe {
        let host = &*host;
        let initial = *host.exrc != 0;
        if (host.execute_env)(c"VIMINIT".as_ptr()) == 1 {
            return *host.exrc != 0;
        }
        let lua = OwnedPath(stdpaths_user_conf_subpath(c"init.lua".as_ptr()));
        let vim = OwnedPath(stdpaths_user_conf_subpath(c"init.vim".as_ptr()));
        if let Some(exrc) = host.load(lua, vim) {
            return exrc;
        }
        let dirs = OwnedPath((host.config_dirs)());
        if let Some(exrc) = visit_config_dirs(dirs, |dir, app, len| {
            let app = slice::from_raw_parts(app, len);
            let lua = config_name(dir, app, host.separator, c"init.lua", false);
            let vim = config_name(dir, app, host.separator, c"init.vim", false);
            host.load(lua, vim)
        }) {
            return exrc;
        }
        if (host.execute_env)(c"EXINIT".as_ptr()) == 1 {
            *host.exrc != 0
        } else {
            initial
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_source_startup_scripts(
    vimrc: *const c_char,
    silent: bool,
    system: extern "C" fn(),
    user: extern "C" fn() -> bool,
    exrc: extern "C" fn(),
    unreadable: extern "C" fn(*const c_char),
    timing: extern "C" fn(*const c_char),
) {
    unsafe {
        if !vimrc.is_null() {
            if !matches!(CStr::from_ptr(vimrc).to_bytes(), b"NONE" | b"NORC")
                && !source(vimrc, false)
            {
                unreadable(vimrc);
            }
        } else if !silent {
            system();
            if user() {
                exrc();
            }
        }
        timing(c"sourcing vimrc file(s)".as_ptr());
    }
}
