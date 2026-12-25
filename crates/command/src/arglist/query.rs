//! Vimscript queries over global, local and shared argument lists.
use super::{ArgList, Entry, Host, current_list, entry_name, list_of, retired, with_current_list};
use crate::allocation::reovim_xstrdup;
use crate::value::{
    TypedPayload, Value, ValueRef, duplicate_bytes, reovim_tv_list_alloc_ret,
    reovim_tv_list_append_string,
    window::{find_win_by_nr_or_id_live, reovim_find_tabwin},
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

fn selected_list(window: &Value, h: &Host) -> *mut ArgList {
    let tv = TypvalRef::from_ref(window);
    if tv.is_unknown() {
        return current_list(h);
    }
    if tv.as_number() == Some(-1) {
        return h.global;
    }
    find_win_by_nr_or_id_live(Some(ValueRef::from_value(window))).map_or(ptr::null_mut(), list_of)
}

pub(super) fn reovim_arglist_argc(args: *mut Value, result: *mut Value, h: &Host) {
    // SAFETY: Caller passes valid `args` and `result` typval pointers.
    unsafe {
        let list = selected_list(&*args, h);
        (*result).set_number(if list.is_null() {
            -1
        } else {
            i64::from((*list).len())
        });
    }
}

pub(super) fn reovim_arglist_argidx(result: *mut Value, _h: &Host) {
    let idx = crate::value::window::host::curwin_live()
        .map_or(0, |w| w.read(reovim_state::typed_refs::win::ARG_INDEX));
    // SAFETY: Caller passes a valid writable `result` typval pointer.
    unsafe {
        (*result).set_number(i64::from(idx));
    }
}

pub(super) fn reovim_arglist_id(args: *mut Value, result: *mut Value, _h: &Host) {
    // SAFETY: Caller passes valid `args` (2 slots) and `result` typval pointers.
    unsafe {
        (*result).set_number(-1);
        if let Some(live_win) =
            reovim_state::typed_refs::LiveWindow::from_raw(reovim_find_tabwin(args, args.add(1)))
        {
            (*result).set_number(i64::from((*list_of(live_win)).id));
        }
    }
}

fn append_entries_to_list(entries: &[Entry], result: *mut Value) {
    // SAFETY: `result` is a valid writable `Value` and every `Entry` in `entries` is initialized.
    unsafe {
        let list = reovim_tv_list_alloc_ret(result, entries.len() as isize);
        for item in entries {
            reovim_tv_list_append_string(list, entry_name(item), -1);
        }
    }
}

pub(super) fn reovim_arglist_argv(args: *mut Value, result: *mut Value, h: &Host) {
    // SAFETY: Caller passes valid `args` and `result` typval pointers.
    unsafe {
        let arg0 = TypvalRef::from_ref(&*args);
        if arg0.is_unknown() {
            let list = &*current_list(h);
            append_entries_to_list(list.entries(), result);
            return;
        }
        let list_ptr = selected_list(&*args.add(1), h);
        let entries: &[Entry] = if list_ptr.is_null() {
            &[]
        } else {
            (*list_ptr).entries()
        };
        (*result).set_payload(TypedPayload::Text(ptr::null_mut()));
        let index = arg0.get_number_or_minus_one() as i32;
        if index >= 0
            && let Some(item) = entries.get(index as usize)
        {
            (*result).set_owned_string(reovim_xstrdup(entry_name(item)));
        } else if index == -1 {
            append_entries_to_list(entries, result);
        }
    }
}

pub fn reovim_arglist_all_default() -> *mut u8 {
    let h = retired::state_host();
    let formatted = with_current_list(|list| {
        let mut names: Vec<&[u8]> = Vec::with_capacity(list.entries().len());
        for item in list.entries() {
            let name = entry_name(item);
            if !name.is_null() {
                // SAFETY: Main-thread current argument list entries have NUL-terminated names when non-null.
                names.push(unsafe { CStr::from_ptr(name.cast()).to_bytes() });
            }
        }
        format_arglist_escaped(&names, h.adjust_slashes.is_none())
    })
    .unwrap_or_default();
    duplicate_bytes(&formatted)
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
