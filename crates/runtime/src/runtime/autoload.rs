//! Resolve Vimscript autoload names and remember scripts already requested by the editor.
use super::source::{START, reovim_do_in_runtimepath, reovim_source_callback};
use crate::allocation::xmemdupz;
use core::slice;
use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex},
};

/// Owned, `Send + Sync` registry of autoload script paths already requested.
static LOADED: LazyLock<Mutex<HashSet<Box<[u8]>>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// Returns whether `name` contains a `#` separator after at least one leading byte.
#[inline]
pub(crate) fn has_valid_autoload_separator(name: &[u8]) -> bool {
    matches!(name.iter().position(|&b| b == b'#'), Some(1..))
}

/// Translates a Vimscript autoload identifier (`foo#bar#func`) into its relative script path
/// (`autoload/foo/bar.vim`).
pub(crate) fn autoload_path(name: &[u8]) -> Vec<u8> {
    let mut path = Vec::with_capacity(name.len() + 14);
    if let Some(end) = name.iter().rposition(|&b| b == b'#') {
        path.extend_from_slice(b"autoload/");
        path.extend(
            name[..end]
                .iter()
                .map(|&b| if b == b'#' { b'/' } else { b }),
        );
    }
    path.extend_from_slice(b".vim");
    path
}

pub unsafe fn reovim_autoload_name(name: *const u8, len: usize) -> *mut u8 {
    // SAFETY: `name` points to `len` valid bytes; returns an `xmemdupz`-allocated NUL-terminated path.
    unsafe {
        let path = autoload_path(slice::from_raw_parts(name, len));
        xmemdupz(path.as_ptr().cast(), path.len()).cast()
    }
}

pub(crate) unsafe fn reovim_script_autoload(name: *const u8, len: usize, reload: bool) -> bool {
    // SAFETY: `name` points to `len` valid bytes.
    let name_bytes = unsafe { slice::from_raw_parts(name, len) };
    if !has_valid_autoload_separator(name_bytes) {
        return false;
    }
    let mut path = autoload_path(name_bytes);
    let previously_loaded = !LOADED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(path.as_slice().into());
    if previously_loaded && !reload {
        return false;
    }
    path.push(0);
    let mut sid = 0_i32;
    // SAFETY: `path` is NUL-terminated and valid for the duration of `reovim_do_in_runtimepath`.
    unsafe {
        reovim_do_in_runtimepath(
            path.as_mut_ptr(),
            START,
            reovim_source_callback,
            (&raw mut sid).cast(),
        ) != 0
    }
}

pub unsafe fn reovim_free_autoload_scriptnames() {
    LOADED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoload_path_and_separator_rules() {
        assert!(!has_valid_autoload_separator(b""));
        assert!(!has_valid_autoload_separator(b"#leading"));
        assert!(!has_valid_autoload_separator(b"no_hash"));
        assert!(has_valid_autoload_separator(b"a#b"));
        assert_eq!(autoload_path(b"foo#bar#func"), b"autoload/foo/bar.vim");
        assert_eq!(autoload_path(b"plain"), b".vim");
        assert_eq!(autoload_path(b"a#b"), b"autoload/a.vim");
    }
}
