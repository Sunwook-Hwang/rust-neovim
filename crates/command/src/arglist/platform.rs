//! Non-Unix startup expansion and Windows shellslash option changes.
use super::{Host, list_of, retired};
use crate::allocation::{reovim_xmalloc, reovim_xstrdup};
use core::ptr;

pub(crate) fn reovim_arglist_expand_startup(
    numbers: *const i32,
    number_count: i32,
    suffixes: *mut *mut u8,
    empty: *mut u8,
    h: &Host,
) {
    // SAFETY: Startup arglist and `suffixes` option pointer are live on the editor main thread.
    unsafe {
        let saved = *suffixes;
        let global = h.global;
        let old =
            reovim_xmalloc(size_of::<*mut u8>() * (*global).entries.len as usize).cast::<*mut u8>();
        *suffixes = empty;
        for (i, item) in (*global).entries().iter().enumerate() {
            *old.add(i) = reovim_xstrdup(item.name);
        }
        let count = (*global).entries.len;
        let mut expanded = ptr::null_mut();
        let mut n = 0;
        if crate::paths::native::expand_wildcards(
            count,
            old,
            &mut n,
            &mut expanded,
            2 | 4 | 8 | 0x200,
        ) != 0
            && n > 0
        {
            retired::alist_set(global, n, expanded, 1, numbers, number_count);
            crate::paths::native::free_wild(count, old);
        }
        *suffixes = saved;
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
