//! Non-Unix startup expansion and Windows shellslash option changes.
use super::{Host, list_of, retired};
use core::ffi::CStr;
use std::ffi::CString;

pub(crate) fn reovim_arglist_expand_startup(numbers: *const i32, number_count: i32, h: &Host) {
    let _suffixes = reovim_base::option_values::SUFFIXES.blank();
    // SAFETY: Startup arglist is live on the editor main thread.
    unsafe {
        let global = h.global;
        let names: Vec<CString> = (*global)
            .entries()
            .iter()
            .map(|item| CStr::from_ptr(item.name_ptr().cast()).to_owned())
            .collect();
        let patterns: Vec<&CStr> = names.iter().map(CString::as_c_str).collect();
        if let Some(files) = crate::paths::native::expand_wildcards(&patterns, 2 | 4 | 8 | 0x200)
            .filter(|files| !files.is_empty())
        {
            retired::alist_set(global, &files, 1, numbers, number_count);
        }
    }
}

fn adjust_list(list: &super::ArgList, adjust: fn(*mut u8)) {
    for item in list.entries() {
        let name = item.name_ptr();
        if !name.is_null() {
            adjust(name);
        }
    }
}

pub(crate) fn reovim_arglist_adjust_slashes(h: &Host) {
    let Some(adjust) = h.adjust_slashes else {
        return;
    };
    super::with_global_list(h, |list| adjust_list(list, adjust));
    for win in reovim_base::live_state::all_windows() {
        if list_of(win) != h.global {
            super::with_window_list(win, |list| adjust_list(list, adjust));
        }
    }
}
