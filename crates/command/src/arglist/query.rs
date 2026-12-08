//! Vimscript queries over global, local and shared argument lists.
use super::{ArgList, Entry, Host, current_list, list_of, retired};
use crate::allocation::{reovim_xmalloc, reovim_xstrdup};
use crate::value::{
    Value, reovim_tv_list_alloc_ret, reovim_tv_list_append_string,
    window::{reovim_find_tabwin, reovim_find_win_by_nr_or_id},
};
use core::{ffi::CStr, ptr};
use reovim_features::safe_facade::TypvalRef;

/// Pure Safe Rust formatter joining argument-list file names with spaces and escaping
/// spaces, backticks, and (on Unix) backslashes.
pub(crate) fn format_arglist_escaped(names: &[&[u8]], escape_backslash: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for &name in names {
        if !out.is_empty() {
            out.push(b' ');
        }
        for &byte in name {
            if matches!(byte, b' ' | b'`') || (escape_backslash && byte == b'\\') {
                out.push(b'\\');
            }
            out.push(byte);
        }
    }
    out
}

unsafe fn selected_list(window: *mut Value, h: &Host) -> *mut ArgList {
    // SAFETY: Caller passes a valid `Value` pointer and live `Host` on the editor main thread.
    unsafe {
        let tv = TypvalRef::from_ref(&*window);
        if tv.is_unknown() {
            return current_list(h);
        }
        if tv.as_number() == Some(-1) {
            return h.global;
        }
        let win = reovim_find_win_by_nr_or_id(window);
        if win.is_null() {
            ptr::null_mut()
        } else {
            list_of(win, h)
        }
    }
}

pub(super) unsafe fn reovim_arglist_argc(args: *mut Value, result: *mut Value, h: &Host) {
    // SAFETY: Caller passes valid `args` and `result` typval pointers.
    unsafe {
        let list = selected_list(args, h);
        (*result).data.number = if list.is_null() {
            -1
        } else {
            i64::from((*list).len())
        };
    }
}

pub(super) unsafe fn reovim_arglist_argidx(result: *mut Value, _h: &Host) {
    // SAFETY: Editor main thread has a valid `curwin` and `result` is writable.
    unsafe {
        (*result).data.number = i64::from(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::current_win(),
            )
            .read(reovim_state::typed_refs::win::ARG_INDEX),
        );
    }
}

pub(super) unsafe fn reovim_arglist_id(args: *mut Value, result: *mut Value, h: &Host) {
    // SAFETY: Caller passes valid `args` (2 slots) and `result` typval pointers.
    unsafe {
        (*result).data.number = -1;
        let win = reovim_find_tabwin(args, args.add(1));
        if !win.is_null() {
            (*result).data.number = i64::from((*list_of(win, h)).id);
        }
    }
}

unsafe fn append_entries_to_list(entries: &[Entry], result: *mut Value) {
    // SAFETY: `result` is a valid writable `Value` and every `Entry` in `entries` is initialized.
    unsafe {
        let list = reovim_tv_list_alloc_ret(result, entries.len() as isize);
        for item in entries {
            reovim_tv_list_append_string(list, retired::alist_name(item), -1);
        }
    }
}

pub(super) unsafe fn reovim_arglist_argv(args: *mut Value, result: *mut Value, h: &Host) {
    // SAFETY: Caller passes valid `args` and `result` typval pointers.
    unsafe {
        let arg0 = TypvalRef::from_ref(&*args);
        if arg0.is_unknown() {
            let list = &*current_list(h);
            append_entries_to_list(list.entries(), result);
            return;
        }
        let list_ptr = selected_list(args.add(1), h);
        let entries: &[Entry] = if list_ptr.is_null() {
            &[]
        } else {
            (*list_ptr).entries()
        };
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        let index = arg0.get_number_checked().unwrap_or(0) as i32;
        if index >= 0
            && let Some(item) = entries.get(index as usize)
        {
            (*result).data.string = reovim_xstrdup(retired::alist_name(item));
        } else if index == -1 {
            append_entries_to_list(entries, result);
        }
    }
}

pub unsafe extern "C" fn reovim_arglist_all_default() -> *mut u8 {
    // SAFETY: Main-thread current argument list entries have NUL-terminated names when non-null.
    unsafe {
        let h = retired::state_host();
        let list = &*current_list(h);
        let mut names: Vec<&[u8]> = Vec::with_capacity(list.entries().len());
        for item in list.entries() {
            let name = retired::alist_name(item);
            if !name.is_null() {
                names.push(CStr::from_ptr(name.cast()).to_bytes());
            }
        }
        let formatted = format_arglist_escaped(&names, h.adjust_slashes.is_none());
        let out = reovim_xmalloc(formatted.len() + 1).cast::<u8>();
        if !formatted.is_empty() {
            ptr::copy_nonoverlapping(formatted.as_ptr(), out, formatted.len());
        }
        *out.add(formatted.len()) = 0;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_arglist_escaped_handles_spaces_backticks_and_backslashes() {
        assert_eq!(format_arglist_escaped(&[], true), b"");
        assert_eq!(
            format_arglist_escaped(&[b"a.rs", b"my file.rs", b"x`y\\z"], true),
            b"a.rs my\\ file.rs x\\`y\\\\z"
        );
        // Windows mode (escape_backslash = false) keeps backslashes unescaped.
        assert_eq!(
            format_arglist_escaped(&[b"C:\\dir\\a b.rs"], false),
            b"C:\\dir\\a\\ b.rs"
        );
    }
}
