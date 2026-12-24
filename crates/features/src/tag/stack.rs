//! Tag stack storage reuses canonical marks and Rust value/container owners.
use crate::safe_facade::{DictMut, ListRef, TypvalKind, TypvalRef};
use crate::value::{self, Dict, List, abi_types::MarkView, mbyte::Position};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::arena::WindowId;
use reovim_base::tag_stack::{Tag, TagSlot};
use std::ffi::CString;

pub(super) const MAX_LINE: i32 = i32::MAX;

fn error(code: i32) {
    let msg = if code == 0 {
        c"E986: Cannot modify the tag stack within tagfunc"
    } else {
        c"E714: List required"
    };
    crate::message::emsg_cstr(msg);
}

// Immutable literal hashes avoid recomputation; table and values stay live.
const fn key_hash(key: &[u8]) -> usize {
    let mut hash = 0usize;
    let mut i = 0;
    while i < key.len() {
        hash = hash.wrapping_mul(101).wrapping_add(key[i] as usize);
        i += 1;
    }
    hash
}
const FROM_HASH: usize = key_hash(b"from");
const ITEMS_HASH: usize = key_hash(b"items");
const CURIDX_HASH: usize = key_hash(b"curidx");
const TAGNAME_HASH: usize = key_hash(b"tagname");
const BUFNR_HASH: usize = key_hash(b"bufnr");
const MATCHNR_HASH: usize = key_hash(b"matchnr");
const USER_DATA_HASH: usize = key_hash(b"user_data");

fn details(tag: &Tag, slot: &TagSlot, out: &mut DictMut<'_>) {
    // SAFETY: The names are NUL-terminated and copied; `list` is owned by `out`.
    unsafe {
        out.add_cstr_ptr("tagname", tag.name.as_ptr().cast());
        out.add_number("matchnr", i64::from(slot.current.wrapping_add(1)));
        out.add_number("bufnr", i64::from(slot.number));
        if let Some(data) = &tag.user_data {
            out.add_cstr_ptr("user_data", data.as_ptr().cast());
        }
        let list = value::reovim_tv_list_alloc(4);
        out.add_list_ptr("from", list);
        let position = slot.position;
        value::reovim_tv_list_append_number(
            list,
            i64::from(if slot.file != -1 { slot.file } else { 0 }),
        );
        value::reovim_tv_list_append_number(list, i64::from(position.line));
        value::reovim_tv_list_append_number(
            list,
            i64::from(if position.col == i32::MAX {
                i32::MAX
            } else {
                position.col.wrapping_add(1)
            }),
        );
        value::reovim_tv_list_append_number(list, i64::from(position.extra));
    }
}

pub(crate) fn reovim_tag_stack_get(w: *mut c_void, out_ptr: *mut Dict) {
    let Some(window) = WindowId::from_ptr(w) else {
        return;
    };
    // Making values does not reach window code, so the stack can stay borrowed.
    // SAFETY: `out_ptr` is a valid mutable `Dict*`; the list and the dicts belong to it.
    window.with_tags(|tags| unsafe {
        let mut out = DictMut::from_mut_ptr(out_ptr).expect("non-null output dict");
        out.add_number("length", tags.len() as i64);
        out.add_number("curidx", tags.index() as i64 + 1);
        let list = value::reovim_tv_list_alloc(2);
        out.add_list_ptr("items", list);
        for (tag, slot) in tags.iter() {
            let d_ptr = value::reovim_tv_dict_alloc();
            value::reovim_tv_list_append_dict(list, d_ptr);
            let mut item_dict = DictMut::from_mut_ptr(d_ptr).expect("tv_dict_alloc non-null");
            details(tag, slot, &mut item_dict);
        }
    });
}

/// The text of a dict item, `None` without one.
fn dict_text(d: *mut Dict, key: &CStr, hash: usize) -> Option<CString> {
    // SAFETY: `d` is a live dict; the text is an allocated NUL-terminated string that belongs to
    // this function.
    unsafe {
        let text = value::dict_owned_string_known(
            d,
            key.as_ptr().cast(),
            key.count_bytes(),
            hash,
            super::retired::dict_number_buffer_ptr(),
        );
        let copy = (!text.is_null()).then(|| CStr::from_ptr(text.cast()).to_owned());
        crate::allocation::xfree(text.cast());
        copy
    }
}

fn add_list(window: WindowId, list: *mut List) {
    // SAFETY: `list`, when non-null, is a valid `list_T` on the editor main thread.
    unsafe {
        let Some(list_ref) = ListRef::from_ptr(list) else {
            return;
        };
        for tv in list_ref.iter() {
            let Some(d) = tv.as_dict_ptr() else {
                continue;
            };
            let from = value::dict_find_known(d, c"from".as_ptr().cast(), 4, FROM_HASH);
            if from.is_null() {
                continue;
            }
            let mut pos = Position {
                line: 0,
                col: 0,
                extra: 0,
            };
            let mut file: i32 = 0;
            if crate::upcalls_l4_eval::reovim_upcall_l4e_e_list2fpos(
                ptr::addr_of_mut!((*from).value),
                (&raw mut pos).cast(),
                &raw mut file,
                ptr::null_mut(),
                false,
            ) == 1
                && let Some(name) = dict_text(d, c"tagname", TAGNAME_HASH)
            {
                if pos.col > 0 {
                    pos.col -= 1;
                }
                let number =
                    value::dict_number_known(d, c"bufnr".as_ptr().cast(), 5, BUFNR_HASH) as i32;
                let current =
                    (value::dict_number_known(d, c"matchnr".as_ptr().cast(), 7, MATCHNR_HASH)
                        as i32)
                        .wrapping_sub(1);
                let user_data = dict_text(d, c"user_data", USER_DATA_HASH);
                window.with_tags(|tags| {
                    *tags.push(Tag { name, user_data }) = TagSlot {
                        position: pos,
                        file,
                        view: MarkView::NONE,
                        current: current.max(0),
                        number,
                    };
                });
            }
        }
    }
}

pub(crate) fn reovim_tag_stack_set(w: *mut c_void, d: *const Dict, action: i32) -> i32 {
    let Some(window) = WindowId::from_ptr(w) else {
        return 0;
    };
    // SAFETY: `d` is a live dict on the editor main thread.
    unsafe {
        if super::retired::tfu_in_use() {
            error(0);
            return 0;
        }
        let mut list = ptr::null_mut();
        let di = value::dict_find_known(d, c"items".as_ptr().cast(), 5, ITEMS_HASH);
        if !di.is_null() {
            let tv = TypvalRef::from_ref(&(*di).value);
            if tv.kind() != TypvalKind::List {
                error(1);
                return 0;
            }
            list = (*di).value.list_ptr();
        }
        let di = value::dict_find_known(d, c"curidx".as_ptr().cast(), 6, CURIDX_HASH);
        if !di.is_null() {
            let idx =
                (TypvalRef::from_ref(&(*di).value).get_number_or_zero() as i32).wrapping_sub(1);
            window.with_tags(|tags| tags.set_index(usize::try_from(idx).unwrap_or(0)));
        }
        if action == i32::from(b't') {
            window.with_tags(|tags| tags.truncate_at_index());
        }
        if !list.is_null() {
            if action == i32::from(b'r') {
                window.with_tags(|tags| tags.clear());
            }
            add_list(window, list);
            window.with_tags(|tags| tags.set_index(tags.len()));
        }
        1
    }
}
