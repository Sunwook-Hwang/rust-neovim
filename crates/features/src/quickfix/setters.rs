//! Quickfix mutation follows live list selection, value ownership and update boundaries.
use super::{Entry, List, Stack, control, flow, retired};
use crate::safe_facade::{DictMut, DictRef, TypvalKind, TypvalRef};
use crate::value::{self, Callback, Dict, DictItem, List as Values, Value};
use core::{
    mem::{MaybeUninit, size_of},
    ptr,
};

/// Pure Safe Rust comparison checking whether `e` is closer than `other` to `(file, line, col)`.
pub(crate) fn entry_is_closer(e: &Entry, other: &Entry, file: i32, line: i32, col: i32) -> bool {
    if file == 0 {
        return false;
    }
    let a = e.buffer != 0 && e.buffer == file;
    let b = other.buffer != 0 && other.buffer == file;
    if !a && b {
        return false;
    } else if a && !b {
        return true;
    }
    if line == 0 {
        return false;
    }
    let distance = |n: i32, target: i32| {
        if n == 0 {
            i32::MAX
        } else {
            n.wrapping_sub(target).wrapping_abs()
        }
    };
    let a = distance(e.line, line);
    let b = distance(other.line, line);
    if a > b {
        return false;
    } else if a < b {
        return true;
    }
    if col == 0 {
        return false;
    }
    distance(e.column, col) < distance(other.column, col)
}

/// Pure Safe Rust resolution of target list index for `setqflist(..., what)`.
fn resolve_set_index(
    current: i32,
    count: i32,
    what: DictRef<'_>,
    action: i32,
    new: &mut bool,
    lookup_id: impl FnOnce(u32) -> i32,
) -> i32 {
    let mut index = current;
    if let Some(v) = what.find("nr") {
        if let Some(num) = v.as_number() {
            if num != 0 {
                index = (num as i32).wrapping_sub(1);
            }
            if (action == 32 || action == 97) && index == count {
                *new = true;
                index = if count <= 0 { 0 } else { count - 1 };
            } else if index < 0 || index >= count {
                return -1;
            } else if action != 32 {
                *new = false;
            }
        } else if v.is_dollar_string() {
            if count > 0 {
                index = count - 1;
            } else if *new {
                index = 0;
            } else {
                return -1;
            }
        } else {
            return -1;
        }
    }
    if !*new && let Some(v) = what.find("id") {
        let Some(num) = v.as_number() else {
            return -1;
        };
        return lookup_id(num as u32);
    }
    index
}

unsafe fn set_callback(l: *mut List, di: *mut DictItem) -> i32 {
    // SAFETY: `l` and `di` are valid main-thread pointers; `cb` is initialized only when `cb_from_tv` returns true.
    unsafe {
        if retired::check_secure() {
            return 0;
        }
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&raw mut (*l).callback);
        let mut cb = MaybeUninit::<Callback>::uninit();
        if crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_from_tv(
            cb.as_mut_ptr(),
            &raw const (*di).value,
        ) {
            (*l).callback = cb.assume_init();
        }
        1
    }
}

unsafe fn add_dict(l: *mut List, d_ptr: *mut Dict, first: bool, valid_entry: &mut bool) -> i32 {
    // SAFETY: `l` and `d_ptr` are valid main-thread quickfix/dict pointers.
    unsafe {
        if first {
            *retired::reovim_qf_buffer_error_seen.get() = false;
        }
        let mut dict = DictMut::from_mut_ptr(d_ptr).expect("non-null entry dict");
        let d = dict.as_ref();
        let numbuf = retired::dict_number_buffer_ptr();
        let filename = d.get_string_raw(c"filename", true, numbuf);
        let module = d.get_string_raw(c"module", true, numbuf);
        let mut buffer = d.get_number_def(c"bufnr", 0) as i32;
        let line = d.get_number_def(c"lnum", 0) as i32;
        let end = d.get_number_def(c"end_lnum", 0) as i32;
        let col = d.get_number_def(c"col", 0) as i32;
        let endcol = d.get_number_def(c"end_col", 0) as i32;
        let visual = d.get_number_def(c"vcol", 0) as i8;
        let nr = d.get_number_def(c"nr", 0) as i32;
        let kind = d.get_string_raw(c"type", false, numbuf);
        let pattern = d.get_string_raw(c"pattern", true, numbuf);
        let mut message = d.get_string_raw(c"text", true, numbuf);
        if message.is_null() {
            message = crate::allocation::xcalloc(1, 1).cast();
        }
        let mut user: Value = core::mem::zeroed();
        dict.get_tv_into(c"user_data", &mut user);
        let d = dict.as_ref();
        let mut valid = !((filename.is_null() && buffer == 0) || (line == 0 && pattern.is_null()));
        if buffer != 0 && value::window::reovim_buflist_findnr(buffer).is_null() {
            if !*retired::reovim_qf_buffer_error_seen.get() {
                *retired::reovim_qf_buffer_error_seen.get() = true;
                crate::message::semsg_bytes(format!("E92: Buffer {buffer} not found").as_bytes());
            }
            valid = false;
            buffer = 0;
        }
        if d.contains("valid") {
            valid = d.get_bool(c"valid", 0);
        }
        let result = flow::reovim_qf_add_entry(
            l,
            ptr::null_mut(),
            filename,
            module,
            buffer,
            message,
            line,
            end,
            col,
            endcol,
            visual,
            pattern,
            nr,
            if kind.is_null() { 0 } else { *kind as i8 },
            &mut user,
            i8::from(valid),
        );
        crate::allocation::xfree(filename.cast());
        crate::allocation::xfree(module.cast());
        crate::allocation::xfree(pattern.cast());
        crate::allocation::xfree(message.cast());
        value::clear_value(&mut user);
        if valid {
            *valid_entry = true;
        }
        result
    }
}

unsafe fn add_entries(
    s: *mut Stack,
    mut index: i32,
    items: *mut Values,
    title: *mut u8,
    action: i32,
) -> i32 {
    // SAFETY: `s`, `items`, and `title` obey Neovim quickfix main-thread contracts.
    unsafe {
        let mut l = (*s).lists.add(index as usize);
        let mut old_last = ptr::null_mut();
        let mut result = 1;
        let mut valid = false;
        let (file, line, col) = if (*l).current.is_null() {
            (0, 0, 0)
        } else {
            let p = &*(*l).current;
            (p.buffer, p.line, p.column)
        };
        let mut first = false;
        let mut nearest = false;
        if action == 32 || index == (*s).count {
            first = true;
            super::reovim_qf_new_list(s, title);
            index = (*s).current;
            l = (*s).lists.add(index as usize);
        } else if action == 97 {
            if (*l).count <= 0 {
                first = true;
            } else {
                old_last = (*l).last;
            }
        } else if action == 114 || action == 117 {
            first = action == 114;
            nearest = action == 117;
            super::reovim_qf_free_items(l);
            super::reovim_qf_title(l, title);
        }
        let mut select: *mut Entry = ptr::null_mut();
        let mut select_index = 0;
        if let Some(list_ref) = crate::safe_facade::ListRef::from_ptr(items) {
            for (pos, tv) in list_ref.iter().enumerate() {
                if let Some(d_ptr) = tv.as_dict_ptr() {
                    result = add_dict(l, d_ptr, pos == 0, &mut valid);
                    if result == 0 {
                        break;
                    }
                    let e = (*l).last;
                    if (first && select.is_null())
                        || (nearest
                            && (select.is_null()
                                || entry_is_closer(&*e, &*select, file, line, col)))
                    {
                        select = e;
                        select_index = (*l).count;
                    }
                }
            }
        }
        if valid {
            (*l).none_valid = false;
        } else if (*l).index == 0 {
            (*l).none_valid = true;
        }
        if !select.is_null() {
            (*l).current = select;
            (*l).index = select_index;
        }
        super::buffer::reovim_qf_buffer_update_native(s, old_last);
        result
    }
}

unsafe fn set_title(s: *mut Stack, index: i32, what: DictRef<'_>, di: *const DictItem) -> i32 {
    // SAFETY: `s` has valid list at `index`; `di` is a valid `DictItem*` in `what`.
    unsafe {
        let l = (*s).lists.add(index as usize);
        if TypvalRef::from_ref(&(*di).value).kind() != TypvalKind::String {
            return 0;
        }
        crate::allocation::xfree((*l).title.cast());
        (*l).title = what.get_string_raw(c"title", true, retired::dict_number_buffer_ptr());
        if index == (*s).current {
            super::buffer::reovim_qf_buffer_titles_native(s);
        }
        1
    }
}

unsafe fn set_items(s: *mut Stack, index: i32, di: *mut DictItem, action: i32) -> i32 {
    // SAFETY: `s` has valid list at `index`; `di` is a valid `DictItem*`.
    unsafe {
        let tv = TypvalRef::from_ref(&(*di).value);
        if tv.kind() != TypvalKind::List {
            return 0;
        }
        let raw_title = (*(*s).lists.add(index as usize)).title;
        let saved = if raw_title.is_null() {
            ptr::null_mut()
        } else {
            let n = crate::text::length(raw_title) + 1;
            let q: *mut u8 = crate::allocation::xmalloc(n).cast();
            ptr::copy_nonoverlapping(raw_title, q, n);
            q
        };
        let result = add_entries(
            s,
            index,
            (*di).value.data.list,
            saved,
            if action == 32 { 97 } else { action },
        );
        crate::allocation::xfree(saved.cast());
        result
    }
}

unsafe fn set_lines(
    s: *mut Stack,
    index: i32,
    what: DictRef<'_>,
    di: *mut DictItem,
    action: i32,
) -> i32 {
    // SAFETY: `s` and `di` are valid main-thread pointers; `p_efm_ptr` is initialized.
    unsafe {
        let mut format = *retired::p_efm_ptr();
        if let Some(efm) = what.find("efm") {
            let Some(ptr) = efm.as_str_ptr() else {
                return 0;
            };
            format = ptr.cast_mut();
        }
        if TypvalRef::from_ref(&(*di).value).as_list_ptr().is_none() {
            return 0;
        }
        if action == 114 || action == 117 {
            super::reovim_qf_free_items((*s).lists.add(index as usize));
        }
        i32::from(
            control::reovim_qf_initialize(
                s,
                index,
                ptr::null(),
                ptr::null_mut(),
                &raw mut (*di).value,
                format,
                false,
                0,
                0,
                ptr::null(),
                ptr::null_mut(),
            ) >= 0,
        )
    }
}

unsafe fn set_context(l: *mut List, di: *mut DictItem) -> i32 {
    // SAFETY: `l` and `di` are valid main-thread pointers; `p` is zero-initialized `Value`.
    unsafe {
        value::reovim_tv_free((*l).context);
        let p = crate::allocation::xcalloc(1, size_of::<Value>()).cast();
        value::reovim_tv_copy(&raw const (*di).value, p);
        (*l).context = p;
        1
    }
}

unsafe fn set_current(s: *mut Stack, l: *mut List, di: *const DictItem) -> i32 {
    // SAFETY: `s`, `l`, and `di` are valid main-thread pointers.
    unsafe {
        let v = TypvalRef::from_ref(&(*di).value);
        let mut index = if v.is_dollar_string() {
            (*l).count
        } else {
            let Some(num) = v.get_number_checked() else {
                return 0;
            };
            num as i32
        };
        if index < 1 {
            return 0;
        }
        index = index.min((*l).count);
        let old = (*l).index;
        let p = control::reovim_qf_nth_entry(l, index, &mut index);
        if p.is_null() {
            return 0;
        }
        (*l).current = p;
        (*l).index = index;
        if (*(*s).lists.add((*s).current as usize)).id == (*l).id {
            super::buffer::reovim_qf_buffer_position_native(s, old);
        }
        1
    }
}

unsafe fn properties(
    s: *mut Stack,
    what_ptr: *const Dict,
    action: i32,
    title_text: *mut u8,
) -> i32 {
    // SAFETY: `s`, `what_ptr`, and `title_text` obey Neovim quickfix setter contracts.
    unsafe {
        let what = DictRef::from_ptr(what_ptr).expect("non-null what dict");
        let mut new = action == 32 || (*s).count <= 0;
        let mut idx = resolve_set_index((*s).current, (*s).count, what, action, &mut new, |id| {
            (*s).id_index(id).map_or(-1, |i| i as i32)
        });
        if idx == -1 {
            return 0;
        }
        if new {
            (*s).current = idx;
            super::reovim_qf_new_list(s, title_text);
            idx = (*s).current;
        }
        let l = (*s).lists.add(idx as usize);
        let mut result = 0;
        for (key, kind) in [
            ("title", 0),
            ("items", 1),
            ("lines", 2),
            ("context", 3),
            ("idx", 4),
            ("quickfixtextfunc", 5),
        ] {
            let Some(di) = what.find_item_ptr(key) else {
                continue;
            };
            result = match kind {
                0 => set_title(s, idx, what, di),
                1 => set_items(s, idx, di, action),
                2 => set_lines(s, idx, what, di, action),
                3 => set_context(l, di),
                4 => set_current(s, l, di),
                _ => set_callback(l, di),
            };
        }
        if new || result == 1 {
            (*l).bump_changed();
        }
        if new {
            super::buffer::reovim_qf_buffer_update_native(s, ptr::null_mut());
        }
        result
    }
}

macro_rules! export {
    ($name:ident, $inner:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native Quickfix/value pointers and services obey the original main-thread lifetime contracts.
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys the Quickfix setter FFI contract.
            unsafe { $inner($($arg),*) }
        }
    };
}
export!(reovim_qf_add_entries, add_entries, (s: *mut Stack, index: i32, items: *mut Values, title: *mut u8, action: i32) -> i32);
export!(reovim_qf_set_properties, properties, (s: *mut Stack, what: *const Dict, action: i32, title: *mut u8) -> i32);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{Payload, UNKNOWN};

    fn make_entry(buffer: i32, line: i32, column: i32) -> Entry {
        Entry {
            next: ptr::null_mut(),
            previous: ptr::null_mut(),
            line,
            end_line: 0,
            buffer,
            column,
            end_column: 0,
            number: 0,
            filename: ptr::null_mut(),
            module: ptr::null_mut(),
            pattern: ptr::null_mut(),
            text: ptr::null_mut(),
            visual: 0,
            valid: 1,
            kind: 0,
            cleared: 0,
            user: Value {
                kind: UNKNOWN,
                lock: 0,
                data: Payload { number: 0 },
            },
        }
    }

    #[test]
    fn entry_is_closer_prefers_matching_buffer_then_line_then_col() {
        let a = make_entry(2, 10, 5);
        let b = make_entry(3, 10, 5);
        assert!(entry_is_closer(&a, &b, 2, 10, 5));
        assert!(!entry_is_closer(&b, &a, 2, 10, 5));
        assert!(!entry_is_closer(&a, &b, 0, 10, 5));

        let c = make_entry(2, 12, 1);
        let d = make_entry(2, 20, 1);
        assert!(entry_is_closer(&c, &d, 2, 10, 1));
        assert!(!entry_is_closer(&d, &c, 2, 10, 1));

        let e1 = make_entry(2, 10, 6);
        let e2 = make_entry(2, 10, 15);
        assert!(entry_is_closer(&e1, &e2, 2, 10, 5));
        assert!(!entry_is_closer(&e2, &e1, 2, 10, 5));
        assert!(!entry_is_closer(&e1, &e2, 2, 10, 0));
    }
}
