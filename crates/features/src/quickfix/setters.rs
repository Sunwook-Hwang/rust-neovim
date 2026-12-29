//! Quickfix mutation follows live list selection, value ownership and update boundaries.
use super::{
    Entry, EntryMark, HeldValue, List, ListHandle, Stack, control, flow, input::Source, retired,
};
use crate::safe_facade::{DictRef, TypvalKind, TypvalRef};
use crate::value::{Value, list_walk::ListWalk, shared::OwnedDict};
use core::ffi::CStr;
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

/// What `setqflist()` and `setloclist()` do with the items, as their action argument says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetAction {
    New,
    Append,
    Replace,
    Update,
    Free,
}

impl SetAction {
    /// The action that a script names with `given`.
    pub(super) const fn parse(given: &[u8]) -> Option<Self> {
        match given {
            b" " => Some(Self::New),
            b"a" => Some(Self::Append),
            b"r" => Some(Self::Replace),
            b"u" => Some(Self::Update),
            b"f" => Some(Self::Free),
            _ => None,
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
    what: &DictRef,
    act: SetAction,
    new: &mut bool,
    lookup_id: impl FnOnce(u32) -> i32,
) -> i32 {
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

fn set_callback(l: &mut List, given: &Value) -> bool {
    if retired::check_secure() {
        return false;
    }
    crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut l.callback);
    if let Some(callback) = crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_from_tv(given) {
        l.callback = callback;
    }
    true
}

/// Adds the entry that `d` describes, and tells whether it is a valid one.
fn add_dict(l: &ListHandle, d: &DictRef, first: bool) -> bool {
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

/// Adds the entries that the dictionaries of the list `items` describe to the list at `index`, in
/// place of the old ones or after them.
pub(crate) fn reovim_qf_add_entries(
    s: &Stack,
    mut index: i32,
    items: &Value,
    title: Option<&CStr>,
    act: SetAction,
) {
    let mut place = s.place(index).unwrap_or_default();
    let mut old_last = None;
    let mut valid = false;
    let (file, line, col) = place.with(|l| {
        l.entries()
            .get(l.current)
            .map_or((0, 0, 0), |e| (e.buffer, e.line, e.column))
    });
    let mut first = false;
    let mut nearest = false;
    if act == SetAction::New || index == s.count.get() {
        first = true;
        s.new_list(title);
        index = s.current.get();
        place = s.place(index).unwrap_or_default();
    } else if act == SetAction::Append {
        let last = place.with(|l| {
            let last = l.entries().len().checked_sub(1)?;
            Some(EntryMark::new(l, last))
        });
        match last {
            None => first = true,
            Some(last) => old_last = Some(place.key(last)),
        }
    } else if act.is_replace_or_update() {
        first = act == SetAction::Replace;
        nearest = act == SetAction::Update;
        place.with(|list| {
            list.free_items();
            list.set_title(title);
        });
    }
    let mut select: Option<EntryMark> = None;
    let mut walk = ListWalk::new(items);
    while let Some(walk) = &mut walk
        // The entry can be freed while its buffer is made: the walk gives a reference of our own.
        && let Some(entry) = walk.step_to_new(|value| value.as_dict().cloned())
    {
        let Some(entry) = entry else {
            continue;
        };
        valid |= add_dict(
            &place,
            &DictRef::from_ref(&entry),
            walk.position() == Some(0),
        );
        select = place.with(|l| {
            let select = select.filter(|select| select.is_in(l));
            let last = l.entries.len().checked_sub(1)?;
            let better = match select {
                None => first || nearest,
                Some(old) => {
                    nearest
                        && entry_is_closer(&l.entries[last], &l.entries[old.at], file, line, col)
                }
            };
            if better {
                Some(EntryMark::new(l, last))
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
        place.key(select).make_current(select.at as i32 + 1);
    }
    super::buffer::reovim_qf_buffer_update(s, old_last);
}

fn set_title(s: &Stack, l: &ListHandle, given: &Value) -> bool {
    let given = TypvalRef::from_ref(given);
    if given.kind() != TypvalKind::String {
        return false;
    }
    let title = given.as_raw().as_text().unwrap_or_default();
    l.with(|l| l.set_title(Some(title)));
    if s.is_current(l) {
        super::buffer::reovim_qf_buffer_titles(s);
    }
    true
}

fn set_items(s: &Stack, l: &ListHandle, index: i32, given: &Value, act: SetAction) -> bool {
    if TypvalRef::from_ref(given).kind() != TypvalKind::List {
        return false;
    }
    let title = l.with(|l| l.title().map(CStr::to_owned));
    let act = if act == SetAction::New {
        SetAction::Append
    } else {
        act
    };
    reovim_qf_add_entries(s, index, given, title.as_deref(), act);
    true
}

/// Fills the list `l` at `index` with the lines `given`. `efm` is the value of the key "efm".
fn set_lines(
    s: &Stack,
    l: &ListHandle,
    index: i32,
    efm: Option<TypvalRef<'_>>,
    given: &Value,
    act: SetAction,
) -> bool {
    if TypvalRef::from_ref(given).as_list().is_none() {
        return false;
    }
    let format = match efm {
        Some(format) => match format.as_nonnull_str_bytes() {
            Some(format) => Some(CString::new(format).unwrap_or_default()),
            None => return false,
        },
        None => None,
    };
    if act.is_replace_or_update() {
        l.with(|list| list.free_items());
    }
    let from = control::Intake {
        source: Source::Value(given),
        format: format.as_deref(),
        title: None,
        encoding: None,
    };
    control::reovim_qf_initialize(s, index, false, &from) >= 0
}

fn set_context(l: &mut List, given: &Value) -> bool {
    l.context = Some(HeldValue::copy_of(given));
    true
}

fn set_current(s: &Stack, index_slot: i32, given: &Value) -> bool {
    let v = TypvalRef::from_ref(given);
    let Some((list_count, l_id)) = s.with_list(index_slot, |l| (l.count(), l.id)) else {
        return false;
    };
    let mut index = if v.is_dollar_string() {
        list_count
    } else {
        let Some(num) = v.get_number_checked() else {
            return false;
        };
        num as i32
    };
    if index < 1 {
        return false;
    }
    index = index.min(list_count);
    let old = s.with_list(index_slot, |l| {
        let old = l.index;
        l.current = control::reovim_qf_nth_entry(l, index, &mut index)?;
        l.index = index;
        Some(old)
    });
    let Some(old) = old.flatten() else {
        return false;
    };
    if s.current_id() == l_id {
        super::buffer::reovim_qf_buffer_position(s, old);
    }
    true
}

/// Gives the list that `what` names, or a new one, the properties that `what` holds. False after an
/// error.
pub(super) fn reovim_qf_set_properties(
    s: &Stack,
    what: &OwnedDict,
    act: SetAction,
    title: &CStr,
) -> bool {
    let mut new = act == SetAction::New || s.is_empty();
    let (current, count) = (s.current.get(), s.count.get());
    let named = DictRef::from_ref(what);
    let mut idx = resolve_set_index(current, count, &named, act, &mut new, |id| {
        s.index_of_id(id).unwrap_or(-1)
    });
    if idx == -1 {
        return false;
    }
    if new {
        s.current.set(idx);
        s.new_list(Some(title));
        idx = s.current.get();
    }
    let l = s.place(idx).unwrap_or_default();
    let mut result = false;
    for key in [
        "title",
        "items",
        "lines",
        "context",
        "idx",
        "quickfixtextfunc",
    ] {
        // Autocommands can change the dictionary: each key is looked up when its turn comes, and
        // its value is a copy.
        let given = what.find_value(key.as_bytes());
        let Some(given) = given.map(|given| HeldValue::copy_of(&given)) else {
            continue;
        };
        // Autocommands of an earlier key may have made the stack smaller: the place of the list
        // is another one then, or the list is gone and there is nothing left to set.
        let at = s.index_of(&l).unwrap_or(idx);
        if at != idx && at >= s.count.get() {
            result = true;
            break;
        }
        idx = at;
        result = match key {
            "title" => set_title(s, &l, &given),
            "items" => set_items(s, &l, idx, &given, act),
            "lines" => {
                let format = what.find_value(b"efm");
                let format = format.as_deref().map(TypvalRef::from_ref);
                set_lines(s, &l, idx, format, &given, act)
            }
            "context" => l.with(|l| set_context(l, &given)),
            "idx" => set_current(s, idx, &given),
            _ => l.with(|l| set_callback(l, &given)),
        };
    }
    if new || result {
        l.with(|list| list.bump_changed());
    }
    if new {
        super::buffer::reovim_qf_buffer_update(s, None);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{UNKNOWN, ValueView};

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
        for (given, action) in [
            (b" ", SetAction::New),
            (b"a", SetAction::Append),
            (b"r", SetAction::Replace),
            (b"u", SetAction::Update),
            (b"f", SetAction::Free),
        ] {
            assert_eq!(SetAction::parse(given), Some(action));
        }
        for given in [&b""[..], b"x", b"ra"] {
            assert_eq!(SetAction::parse(given), None);
        }
        assert!(SetAction::New.is_new_or_append());
        assert!(SetAction::Append.is_new_or_append());
        assert!(!SetAction::Replace.is_new_or_append());
        assert!(SetAction::Replace.is_replace_or_update());
        assert!(SetAction::Update.is_replace_or_update());
    }
}
