//! Construct the ordered default runtimepath from the editor installation and XDG directories.
use super::search::path_limit;
use crate::{
    allocation::HeapText,
    environment::{
        exepath_prefix,
        stdpaths::{appname_bytes, stdpaths_get_xdg_var_bytes},
        vim_getenv,
    },
    filesystem::os_isdir,
};
use core::ffi::CStr;

/// The directory of the libraries that nvim ships; none when its name is too long.
pub fn reovim_get_lib_dir() -> Option<HeapText> {
    let default_dir = reovim_base::editor_globals::DEFAULT_LIB_DIR;
    if !default_dir.is_empty() && os_isdir(default_dir) {
        return Some(HeapText::from(default_dir));
    }
    let mut path = vec![0; path_limit()];
    let prefix = exepath_prefix();
    path[..prefix.len()].copy_from_slice(&prefix);
    crate::paths::native::append(&mut path, b"lib/nvim").then(|| HeapText::copy_until_nul(&path))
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

/// The default of 'runtimepath', if it has an entry at all.
pub(crate) fn reovim_runtimepath_default(clean: bool) -> Option<Vec<u8>> {
    let home = |index| {
        (!clean)
            .then(|| stdpaths_get_xdg_var_bytes(index))
            .flatten()
    };
    let data_home = home(1).unwrap_or_default();
    let config_home = home(0).unwrap_or_default();
    let runtime = vim_getenv(c"VIMRUNTIME").unwrap_or_default();
    let lib = reovim_get_lib_dir();
    let lib = lib.as_deref().map_or(&[][..], CStr::to_bytes);
    let data_dirs = stdpaths_get_xdg_var_bytes(6).unwrap_or_default();
    let config_dirs = stdpaths_get_xdg_var_bytes(5).unwrap_or_default();
    let app = appname_bytes(false);
    let mut out = RuntimePath {
        bytes: Vec::new(),
        app: &app,
        sep: crate::paths::native::separator_byte(),
    };
    out.home(&config_home, false, &[]);
    out.directories(&config_dirs, &[], false);
    out.home(&data_home, true, &[b"site"]);
    out.directories(&data_dirs, &[b"site"], false);
    out.directory(&runtime, None, &[]);
    out.directory(lib, None, &[]);
    out.directories(&data_dirs, &[b"site", b"after"], true);
    out.home(&data_home, true, &[b"site", b"after"]);
    out.directories(&config_dirs, &[b"after"], true);
    out.home(&config_home, false, &[b"after"]);
    out.bytes.pop().map(|_| out.bytes)
}

/// `runtimepath_default()`: a text that the caller frees, null without an entry. Exported for
/// `ffi.cdef` callers in user configurations.
#[unsafe(export_name = "runtimepath_default")]
pub extern "C" fn c_runtimepath_default(clean: bool) -> *mut u8 {
    reovim_runtimepath_default(clean).map_or(core::ptr::null_mut(), |path| {
        reovim_base::heap_text::HeapText::copy_of(&path).into_raw()
    })
}
