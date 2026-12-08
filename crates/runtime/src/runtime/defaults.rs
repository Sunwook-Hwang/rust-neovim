//! Construct the ordered default runtimepath from the editor installation and XDG directories.
use super::search::path_limit;
use crate::{
    allocation::{xfree, xmemdupz, xstrdup},
    environment::{
        reovim_get_appname, reovim_stdpaths_get_xdg_var, reovim_vim_get_prefix_from_exepath,
        reovim_vim_getenv,
    },
    filesystem::reovim_os_isdir,
};
use core::{ffi::CStr, ptr};

pub fn reovim_get_lib_dir() -> *mut u8 {
    // SAFETY: Main-thread read of global `default_lib_dir` and executable path prefix.
    unsafe {
        if **(&raw const crate::startup::globals_retired::default_lib_dir).cast::<*const u8>() != 0
            && reovim_os_isdir(
                *(&raw const crate::startup::globals_retired::default_lib_dir).cast::<*const u8>(),
            )
        {
            return xstrdup(
                *(&raw const crate::startup::globals_retired::default_lib_dir).cast::<*const u8>(),
            );
        }
        let mut path = vec![0; path_limit()];
        reovim_vim_get_prefix_from_exepath(path.as_mut_ptr());
        if crate::paths::native::append(path.as_mut_ptr(), c"lib/nvim".as_ptr().cast(), path.len())
            == 0
        {
            return ptr::null_mut();
        }
        xstrdup(path.as_ptr())
    }
}

fn comma_escaped(out: &mut Vec<u8>, path: &[u8]) {
    for &byte in path {
        if byte == b',' {
            out.push(b'\\');
        }
        out.push(byte);
    }
}

struct RuntimePath<'a> {
    bytes: Vec<u8>,
    app: &'a [u8],
    sep: u8,
}

impl RuntimePath<'_> {
    fn directory(&mut self, path: &[u8], app: Option<&[u8]>, suffix: &[&[u8]]) {
        let Some(&last) = path.last() else { return };
        comma_escaped(&mut self.bytes, path);
        if let Some(app) = app {
            if !crate::paths::native::is_separator(last) {
                self.bytes.push(self.sep);
            }
            self.bytes.extend_from_slice(app);
            for component in suffix {
                self.bytes.push(self.sep);
                self.bytes.extend_from_slice(component);
            }
        }
        self.bytes.push(b',');
    }

    fn home(&mut self, path: &[u8], data: bool, suffix: &[&[u8]]) {
        if path.is_empty() {
            return;
        }
        let mut app = self.app.to_vec();
        if cfg!(windows) && data {
            app.extend_from_slice(b"-data");
        }
        // The editor exposes the most recently formatted home application name in IObuff.
        // SAFETY: `app` is a valid non-empty byte slice and writes to `IObuff` happen on the main thread.
        unsafe {
            crate::environment::store_display_name(&app);
        }
        self.directory(path, Some(&app), suffix);
    }

    fn directories(&mut self, list: &[u8], suffix: &[&[u8]], reverse: bool) {
        let mut paths = list.split(|&byte| byte == if cfg!(windows) { b';' } else { b':' });
        while let Some(path) = if reverse {
            paths.next_back()
        } else {
            paths.next()
        } {
            self.directory(path, Some(self.app), suffix);
        }
    }
}

pub(crate) fn reovim_runtimepath_default(clean: bool) -> *mut u8 {
    // SAFETY: Main-thread construction of default runtimepath from XDG/env C strings.
    unsafe {
        let home = |key| {
            if clean {
                ptr::null_mut()
            } else {
                reovim_stdpaths_get_xdg_var(key)
            }
        };
        let owned = [
            home(1),
            home(0),
            reovim_vim_getenv(c"VIMRUNTIME".as_ptr().cast()),
            reovim_get_lib_dir(),
            reovim_stdpaths_get_xdg_var(6),
            reovim_stdpaths_get_xdg_var(5),
        ];
        let [data_home, config_home, runtime, lib, data_dirs, config_dirs] = owned.map(|p| {
            if p.is_null() {
                &[][..]
            } else {
                CStr::from_ptr(p.cast()).to_bytes()
            }
        });
        let mut out = RuntimePath {
            bytes: Vec::new(),
            app: CStr::from_ptr(reovim_get_appname(false).cast()).to_bytes(),
            sep: crate::paths::native::separator_byte(),
        };
        out.home(config_home, false, &[]);
        out.directories(config_dirs, &[], false);
        out.home(data_home, true, &[b"site"]);
        out.directories(data_dirs, &[b"site"], false);
        out.directory(runtime, None, &[]);
        out.directory(lib, None, &[]);
        out.directories(data_dirs, &[b"site", b"after"], true);
        out.home(data_home, true, &[b"site", b"after"]);
        out.directories(config_dirs, &[b"after"], true);
        out.home(config_home, false, &[b"after"]);
        let value = if out.bytes.pop().is_some() {
            xmemdupz(out.bytes.as_ptr().cast(), out.bytes.len())
        } else {
            ptr::null_mut()
        };
        for value in owned {
            xfree(value.cast());
        }
        value
    }
}
