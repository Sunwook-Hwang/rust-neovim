//! Resolve Vimscript autoload names and remember scripts already requested by the editor.
use super::source::{START, reovim_do_in_runtimepath, reovim_source_callback};
use crate::{
    allocation::{xfree, xmemdupz},
    garray::{GArray, ga_clear_strings, ga_grow},
};
use core::{ffi::CStr, ptr, slice};
use reovim_base::SyncCell;
// Like the script table, the autoload registry is mutated on the editor thread.
static LOADED: SyncCell<GArray> = SyncCell::new(GArray {
    len: 0,
    maxlen: 0,
    itemsize: size_of::<*mut u8>() as i32,
    growsize: 4,
    data: ptr::null_mut(),
});
pub unsafe fn reovim_autoload_name(name: *const u8, len: usize) -> *mut u8 {
    // SAFETY: `name` points to `len` valid bytes; returns an `xmemdupz`-allocated NUL-terminated path.
    unsafe {
        let name = slice::from_raw_parts(name, len);
        let mut path = Vec::new();
        if let Some(end) = name.iter().rposition(|&b| b == b'#') {
            path.extend_from_slice(b"autoload/");
            path.extend(
                name[..end]
                    .iter()
                    .map(|&b| if b == b'#' { b'/' } else { b }),
            );
        }
        path.extend_from_slice(b".vim");
        xmemdupz(path.as_ptr().cast(), path.len()).cast()
    }
}
pub(crate) unsafe fn reovim_script_autoload(name: *const u8, len: usize, reload: bool) -> bool {
    // SAFETY: `name` points to `len` valid bytes and `LOADED` is mutated only on the main thread.
    unsafe {
        if !matches!(
            slice::from_raw_parts(name, len)
                .iter()
                .position(|&b| b == b'#'),
            Some(1..)
        ) {
            return false;
        }
        let file = reovim_autoload_name(name, len);
        let previously_loaded = (0..(*LOADED.get()).len as usize).any(|i| {
            let stored = *(*LOADED.get()).data.cast::<*mut u8>().add(i);
            CStr::from_ptr(stored.cast()) == CStr::from_ptr(file.cast())
        });
        if !previously_loaded {
            ga_grow(LOADED.get(), 1);
            *(*LOADED.get())
                .data
                .cast::<*mut u8>()
                .add((*LOADED.get()).len as usize) = file;
            (*LOADED.get()).len += 1;
        }
        let mut sid = 0_i32;
        let ok = (!previously_loaded || reload)
            && reovim_do_in_runtimepath(file, START, reovim_source_callback, (&raw mut sid).cast())
                != 0;
        if previously_loaded {
            xfree(file.cast());
        }
        ok
    }
}
pub unsafe fn reovim_free_autoload_scriptnames() {
    // SAFETY: Main-thread shutdown freeing the global `LOADED` string array.
    unsafe {
        ga_clear_strings(LOADED.get());
    }
}
