//! Quickfix mutation follows live list selection, value ownership and update boundaries.
use super::{
    Entry, EntryKey, HeldValue, List, ListHandle, Stack, StackHandle, control, flow, retired,
};
use crate::safe_facade::{DictRef, TypvalKind, TypvalRef};
use crate::value::TypedPayload;
use crate::value::list_walk::ListWalk;
use crate::value::{self, Callback, Dict, List as Values, Value};
use core::{ffi::CStr, ptr};
use reovim_base::buffer_store::BufferNumber;
use std::ffi::CString;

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

/// Typed `setqflist()` / `setloclist()` action code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetAction {
    New,     // ' ' (32)
    Append,  // 'a' (97)
    Replace, // 'r' (114)
    Update,  // 'u' (117)
    Other(i32),
}

impl SetAction {
    #[inline]
    const fn from_raw(action: i32) -> Self {
        match action {
            32 => Self::New,
            97 => Self::Append,
            114 => Self::Replace,
            117 => Self::Update,
            other => Self::Other(other),
        }
    }

    #[inline]
    const fn is_replace_or_update(self) -> bool {
        matches!(self, Self::Replace | Self::Update)
    }

    #[inline]
    const fn is_new_or_append(self) -> bool {
        matches!(self, Self::New | Self::Append)
    }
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
    let act = SetAction::from_raw(action);
    let mut index = current;
    if let Some(v) = what.find("nr") {
        if let Some(num) = v.as_number() {
            if num != 0 {
                index = (num as i32).wrapping_sub(1);
            }
            if act.is_new_or_append() && index == count {
                *new = true;
                index = if count <= 0 { 0 } else { count - 1 };
            } else if index < 0 || index >= count {
                return -1;
            } else if act != SetAction::New {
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

fn set_callback(l: &mut List, given: &Value) -> i32 {
    if retired::check_secure() {
        return 0;
    }
    crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut l.callback);
    if let Some(callback) = crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_from_tv(given) {
        l.callback = callback;
    }
    1
}

/// Adds the entry that `d` describes, and tells whether it is a valid one.
fn add_dict(l: ListHandle, d: DictRef<'_>, first: bool) -> bool {
    if first {
        retired::set_buffer_error_seen(false);
    }
    // The dictionary can be changed by the autocommands of a new buffer.
    let text = |key: &[u8]| d.with_text(key, CStr::to_owned);
    let filename = text(b"filename");
    let module = text(b"module");
    let mut buffer = d.get_number_def(b"bufnr", 0) as i32;
    let line = d.get_number_def(b"lnum", 0) as i32;
    let end_line = d.get_number_def(b"end_lnum", 0) as i32;
    let column = d.get_number_def(b"col", 0) as i32;
    let end_column = d.get_number_def(b"end_col", 0) as i32;
    let visual = d.get_number_def(b"vcol", 0) as i8;
    let number = d.get_number_def(b"nr", 0) as i32;
    let kind = d.with_text(b"type", |kind| kind.to_bytes_with_nul()[0] as i8);
    let pattern = text(b"pattern");
    let message = text(b"text").unwrap_or_default();
    let user = d.value(b"user_data").map(HeldValue::copy_of);
    let mut valid = !((filename.is_none() && buffer == 0) || (line == 0 && pattern.is_none()));
    if buffer != 0 && !BufferNumber::from(buffer).is_live() {
        if !retired::buffer_error_seen() {
            retired::set_buffer_error_seen(true);
            crate::message::semsg_bytes(format!("E92: Buffer {buffer} not found").as_bytes());
        }
        valid = false;
        buffer = 0;
    }
    if d.contains("valid") {
        valid = d.get_bool(b"valid", 0);
    }
    let new = flow::NewEntry {
        buffer,
        name: filename.as_deref(),
        in_directory: false,
        module: module.as_deref(),
        text: message.into(),
        line,
        end_line,
        column,
        end_column,
        visual,
        pattern: pattern.as_deref(),
        number,
        kind: kind.unwrap_or(0),
        user,
        valid,
    };
    flow::reovim_qf_add_entry(l, new);
    valid
}

/// Adds or replaces quickfix entries from a Vimscript `List` of entry dicts.
pub(crate) fn reovim_qf_add_entries(
    s: *mut Stack,
    mut index: i32,
    items: *mut Values,
    title: *mut u8,
    action: i32,
) -> i32 {
    // SAFETY: `s`, `items`, and `title` obey Neovim quickfix main-thread contracts.
    unsafe {
        let act = SetAction::from_raw(action);
        let mut l = (*s).list_ptr_mut(index);
        let mut old_last = None;
        let mut valid = false;
        let (file, line, col) = (*l)
            .entries()
            .get((*l).contents.current)
            .map_or((0, 0, 0), |e| (e.buffer, e.line, e.column));
        let mut first = false;
        let mut nearest = false;
        if act == SetAction::New || index == (*s).count {
            first = true;
            super::reovim_qf_new_list(s, title);
            index = (*s).current;
            l = (*s).list_ptr_mut(index);
        } else if act == SetAction::Append {
            match (*l).entries().len().checked_sub(1) {
                None => first = true,
                Some(last) => old_last = Some(EntryKey::new(&mut *l, last)),
            }
        } else if act.is_replace_or_update() {
            first = act == SetAction::Replace;
            nearest = act == SetAction::Update;
            if let Some(list) = l.as_mut() {
                let title_cstr =
                    (!title.is_null()).then(|| core::ffi::CStr::from_ptr(title.cast()));
                list.free_items();
                list.set_title(title_cstr);
            }
        }
        let place = ListHandle::new(&mut *l);
        // The entry to select. User code that runs for a new buffer can free it.
        let mut select: Option<EntryKey> = None;
        let mut walk = ListWalk::new(&Value::new(TypedPayload::List(items)));
        while let Some(walk) = &mut walk
            && let Some(entry) = walk.step_to_new(Value::dict_ptr)
        {
            // The entry can be freed while its buffer is made.
            let Some(entry) = entry.as_mut().map(crate::value::owned::OwnedDict::share) else {
                continue;
            };
            valid |= add_dict(place, DictRef::from_ref(&entry), walk.position() == Some(0));
            select = select.filter(|select| select.is_there());
            select = place.with(|l| {
                let last = l.entries.len().checked_sub(1)?;
                let better = match select {
                    None => first || nearest,
                    Some(old) => {
                        nearest
                            && entry_is_closer(
                                &l.entries[last],
                                &l.entries[old.at],
                                file,
                                line,
                                col,
                            )
                    }
                };
                if better {
                    Some(EntryKey::new(l, last))
                } else {
                    select
                }
            });
        }
        place.with(|l| {
            if valid {
                l.none_valid = false;
            } else if l.index == 0 {
                l.none_valid = true;
            }
        });
        if let Some(select) = select {
            select.make_current(select.at as i32 + 1);
        }
        super::buffer::reovim_qf_buffer_update_native(s, old_last);
        1
    }
}

fn set_title(s: StackHandle, l: ListHandle, given: &Value) -> i32 {
    let given = TypvalRef::from_ref(given);
    if given.kind() != TypvalKind::String {
        return 0;
    }
    let title = CString::new(given.as_str_bytes().unwrap_or(b"")).unwrap_or_default();
    l.with(|l| l.set_title(Some(&title)));
    if s.with(|s| s.current_list_ptr()) == l.as_ptr() {
        super::buffer::reovim_qf_buffer_titles_native(s.as_ptr());
    }
    1
}

fn set_items(s: StackHandle, l: ListHandle, index: i32, given: &Value, action: i32) -> i32 {
    let tv = TypvalRef::from_ref(given);
    if tv.kind() != TypvalKind::List {
        return 0;
    }
    let title = l.with(|l| l.title().map(CStr::to_owned));
    reovim_qf_add_entries(
        s.as_ptr(),
        index,
        tv.as_list_ptr().unwrap_or(ptr::null_mut()),
        title
            .as_ref()
            .map_or(ptr::null_mut(), |title| title.as_ptr().cast_mut().cast()),
        if action == 32 { 97 } else { action },
    )
}

fn set_lines(
    s: StackHandle,
    l: ListHandle,
    index: i32,
    what: DictRef<'_>,
    given: &Value,
    action: i32,
) -> i32 {
    if TypvalRef::from_ref(given).as_list_ptr().is_none() {
        return 0;
    }
    let errorformat = reovim_base::option_values::ERRORFORMAT.read();
    let mut format = errorformat.as_ptr().cast_mut().cast::<u8>();
    if let Some(efm) = what.find("efm") {
        let Some(ptr) = efm.as_str_ptr() else {
            return 0;
        };
        format = ptr.cast_mut();
    }
    if action == 114 || action == 117 {
        l.with(|list| list.free_items());
    }
    i32::from(
        control::reovim_qf_initialize(
            s.as_ptr(),
            index,
            ptr::null(),
            ptr::null_mut(),
            ptr::from_ref(given).cast_mut(),
            format,
            false,
            0,
            0,
            ptr::null(),
            ptr::null_mut(),
        ) >= 0,
    )
}

fn set_context(l: &mut List, given: &Value) -> i32 {
    l.context = Some(HeldValue::copy_of(given));
    1
}

fn set_current(s: &mut Stack, index_slot: i32, given: &Value) -> i32 {
    let v = TypvalRef::from_ref(given);
    let cur_id = s.current_slot().map_or(0, |list| list.id);
    let Some(l) = usize::try_from(index_slot).ok().and_then(|i| s.slot_mut(i)) else {
        return 0;
    };
    let list_count = l.count();
    let mut index = if v.is_dollar_string() {
        list_count
    } else {
        let Some(num) = v.get_number_checked() else {
            return 0;
        };
        num as i32
    };
    if index < 1 {
        return 0;
    }
    index = index.min(list_count);
    let old = l.index;
    let l_id = l.id;
    let Some(at) = control::reovim_qf_nth_entry(l, index, &mut index) else {
        return 0;
    };
    l.current = at;
    l.index = index;
    if cur_id == l_id {
        super::buffer::reovim_qf_buffer_position_native(s, old);
    }
    1
}

/// Applies `what` dictionary properties to the quickfix/location list stack `s`.
pub(crate) fn reovim_qf_set_properties(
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
        let stack = StackHandle::new(s).expect("a quickfix stack");
        let l = ListHandle::new(&mut *(*s).list_ptr_mut(idx));
        let mut result = 0;
        for (key, kind) in [
            ("title", 0),
            ("items", 1),
            ("lines", 2),
            ("context", 3),
            ("idx", 4),
            ("quickfixtextfunc", 5),
        ] {
            let Some(given) = what.find(key).map(|given| given.as_raw()) else {
                continue;
            };
            // Autocommands of an earlier key may have made the stack smaller: the place of the list
            // is another one then, or the list is gone and there is nothing left to set.
            let at = (*s).index_of(l).unwrap_or(idx);
            if at != idx && at >= (*s).count {
                result = 1;
                break;
            }
            idx = at;
            result = match kind {
                0 => set_title(stack, l, given),
                1 => set_items(stack, l, idx, given, action),
                2 => set_lines(stack, l, idx, what, given, action),
                3 => l.with(|l| set_context(l, given)),
                4 => set_current(&mut *s, idx, given),
                _ => l.with(|l| set_callback(l, given)),
            };
        }
        if new || result == 1 {
            l.with(|list| list.bump_changed());
        }
        if new {
            super::buffer::reovim_qf_buffer_update_native(s, None);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{TypedPayload, UNKNOWN};

    fn make_entry(buffer: i32, line: i32, column: i32) -> Entry {
        Entry {
            line,
            buffer,
            column,
            valid: true,
            ..Entry::default()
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

    #[test]
    fn set_action_classifies_vim_action_bytes() {
        assert_eq!(SetAction::from_raw(b' ' as i32), SetAction::New);
        assert_eq!(SetAction::from_raw(b'a' as i32), SetAction::Append);
        assert_eq!(SetAction::from_raw(b'r' as i32), SetAction::Replace);
        assert_eq!(SetAction::from_raw(b'u' as i32), SetAction::Update);
        assert!(SetAction::New.is_new_or_append());
        assert!(SetAction::Append.is_new_or_append());
        assert!(!SetAction::Replace.is_new_or_append());
        assert!(SetAction::Replace.is_replace_or_update());
        assert!(SetAction::Update.is_replace_or_update());
    }
}
