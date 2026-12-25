//! Tag stack storage reuses canonical marks and Rust value/container owners.
use crate::safe_facade::{DictMut, ListRef, TypvalKind, TypvalRef};
use crate::value::{self, Dict, abi_types::MarkView, mbyte::Position};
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

fn details(tag: &Tag, slot: &TagSlot, out: &mut value::DictMut<'_>) {
    out.add_string(b"tagname", tag.name.as_bytes());
    out.add_number(b"matchnr", i64::from(slot.current.wrapping_add(1)));
    out.add_number(b"bufnr", i64::from(slot.number));
    if let Some(data) = &tag.user_data {
        out.add_string(b"user_data", data.as_bytes());
    }
    out.add_new_list(b"from", 4, |list| {
        let position = slot.position;
        list.append_number(i64::from(if slot.file != -1 { slot.file } else { 0 }));
        list.append_number(i64::from(position.line));
        list.append_number(i64::from(if position.col == i32::MAX {
            i32::MAX
        } else {
            position.col.wrapping_add(1)
        }));
        list.append_number(i64::from(position.extra));
    });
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
        let mut list = value::ListMut::alloc(2).expect("tv_list_alloc non-null");
        out.add_list_ptr("items", list.as_ptr());
        for (tag, slot) in tags.iter() {
            let mut item_dict = value::DictMut::alloc().expect("tv_dict_alloc non-null");
            details(tag, slot, &mut item_dict);
            list.append_dict(item_dict);
        }
    });
}

fn add_list(window: WindowId, list_ref: ListRef<'_>) {
    for tv in list_ref.iter() {
        let Some(d) = tv.as_raw().as_dict() else {
            continue;
        };
        let Some(from) = d.find_value(b"from") else {
            continue;
        };
        let text = |key: &[u8]| d.with_text(key, CStr::to_owned);
        let number = |key: &[u8]| d.number(key).unwrap_or(0) as i32;
        // SAFETY: `from` is live, and reading it does not change it.
        unsafe {
            let mut pos = Position {
                line: 0,
                col: 0,
                extra: 0,
            };
            let mut file: i32 = 0;
            if crate::upcalls_l4_eval::reovim_upcall_l4e_e_list2fpos(
                ptr::from_ref(from).cast_mut(),
                (&raw mut pos).cast(),
                &raw mut file,
                ptr::null_mut(),
                false,
            ) == 1
                && let Some(name) = text(b"tagname")
            {
                if pos.col > 0 {
                    pos.col -= 1;
                }
                let file_number = number(b"bufnr");
                let current = number(b"matchnr").wrapping_sub(1);
                let user_data = text(b"user_data");
                window.with_tags(|tags| {
                    *tags.push(Tag { name, user_data }) = TagSlot {
                        position: pos,
                        file,
                        view: MarkView::NONE,
                        current: current.max(0),
                        number: file_number,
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
        let d = &*d;
        let mut list = ptr::null_mut();
        if let Some(items) = d.find_value(b"items") {
            if TypvalRef::from_ref(items).kind() != TypvalKind::List {
                error(1);
                return 0;
            }
            list = items.list_ptr();
        }
        if let Some(index) = d.find_value(b"curidx") {
            let idx = (TypvalRef::from_ref(index).get_number_or_zero() as i32).wrapping_sub(1);
            window.with_tags(|tags| tags.set_index(usize::try_from(idx).unwrap_or(0)));
        }
        if action == i32::from(b't') {
            window.with_tags(|tags| tags.truncate_at_index());
        }
        if let Some(list_ref) = ListRef::from_ptr(list) {
            if action == i32::from(b'r') {
                window.with_tags(|tags| tags.clear());
            }
            add_list(window, list_ref);
            window.with_tags(|tags| tags.set_index(tags.len()));
        }
        1
    }
}
