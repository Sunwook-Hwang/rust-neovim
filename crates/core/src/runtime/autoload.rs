//! Resolve Vimscript autoload names and remember scripts already requested by the editor.
use super::{
    reovim_allocation_host, reovim_array_host,
    source::{START, reovim_do_in_runtimepath, reovim_source_callback},
};
use crate::{
    allocation::{reovim_xfree, reovim_xmemdupz},
    garray::{GArray, reovim_ga_clear_strings, reovim_ga_grow},
};
use core::{ffi::CStr, ptr, slice};
// Like the script table, the autoload registry is mutated on the editor thread.
static mut LOADED: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: size_of::<*mut u8>() as i32,
    growsize: 4,
    data: ptr::null_mut(),
};
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_autoload_name(name: *const u8, len: usize) -> *mut u8 {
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
        reovim_xmemdupz(
            path.as_ptr().cast(),
            path.len(),
            &raw const reovim_allocation_host,
        )
        .cast()
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_script_autoload(name: *const u8, len: usize, reload: bool) -> bool {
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
        let previously_loaded = (0..LOADED.len as usize).any(|i| {
            let stored = *LOADED.data.cast::<*mut u8>().add(i);
            CStr::from_ptr(stored.cast()) == CStr::from_ptr(file.cast())
        });
        if !previously_loaded {
            reovim_ga_grow(&raw const reovim_array_host, &raw mut LOADED, 1);
            *LOADED.data.cast::<*mut u8>().add(LOADED.len as usize) = file;
            LOADED.len += 1;
        }
        let mut sid = 0_i32;
        let ok = (!previously_loaded || reload)
            && reovim_do_in_runtimepath(file, START, reovim_source_callback, (&raw mut sid).cast())
                != 0;
        if previously_loaded {
            reovim_xfree(file.cast(), &raw const reovim_allocation_host);
        }
        ok
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_free_autoload_scriptnames() {
    unsafe {
        reovim_ga_clear_strings(&raw const reovim_array_host, &raw mut LOADED);
    }
}
