//! List initialization, copying and navigation keep live Native state boundaries.
use super::{
    Entry, EntryMark, HeldValue, List, Stack,
    adjacent::EntryNode,
    flow,
    flow::NextLine,
    input::State,
    parser::{self, Fields},
    retired, stacks,
};
use crate::allocation::reovim_xstrdup as duplicate;
use crate::value::TypedPayload;
use crate::value::{self, Value};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_state::typed_refs::{LiveWindow, LiveWindowMut, win};
const BUFFER_FORMAT: usize = 10824;

/// Initializes or appends quickfix/location-list entries from an input source.
#[allow(clippy::too_many_arguments)]
pub(crate) fn reovim_qf_initialize(
    stack: &Stack,
    index: i32,
    file: *const u8,
    buffer: *mut c_void,
    value: *mut Value,
    format: *mut u8,
    new: bool,
    first: i32,
    last: i32,
    title: *const u8,
    encoding: *mut u8,
) -> i32 {
    // SAFETY: Caller passes valid `Stack*`, optional source pointers, and main-thread editor state.
    unsafe {
        let mut state = State::new();
        let mut fields = Fields::new();
        let mut old = None;
        // Autocommands of a new buffer can change the stack: this stays the place of the list.
        let mut list = stack.place(index);
        let mut result = -1;
        retired::clear_last_buffer();
        if state.setup(
            encoding,
            (!file.is_null()).then(|| core::ffi::CStr::from_ptr(file.cast())),
            value,
            buffer,
            first,
            last,
        ) {
            let adding;
            if new || index == stack.count.get() {
                stack.new_list((!title.is_null()).then(|| CStr::from_ptr(title.cast())));
                list = stack.current_place();
                adding = false;
            } else {
                adding = true;
                old = list.as_ref().and_then(|place| {
                    let last = place.with(|list| {
                        let last = list.entries().len().checked_sub(1)?;
                        Some(EntryMark::new(list, last))
                    })?;
                    Some(place.key(last))
                });
            }
            let format = if ptr::eq(
                format,
                reovim_base::option_values::ERRORFORMAT
                    .read()
                    .as_ptr()
                    .cast(),
            ) && value.is_null()
                && !buffer.is_null()
            {
                let local = *buffer.add(BUFFER_FORMAT).cast::<*mut u8>();
                if *local != 0 { local } else { format }
            } else {
                format
            };
            let format_bytes = CStr::from_ptr(format.cast()).to_bytes();
            let mut cached = retired::take_format_cache();
            let cache_hit = cached
                .as_ref()
                .is_some_and(|(cached_fmt, _)| cached_fmt.as_slice() == format_bytes);
            if !cache_hit {
                cached = None;
                retired::set_fmt_start_idx(None);
                if let Some(parsed) = parser::parse_efm_list(format_bytes) {
                    cached = Some((format_bytes.to_vec(), parsed));
                }
            }
            let mut failed = cached.is_none();
            if let Some((_, formats)) = cached.as_mut()
                && let Some(place) = &list
            {
                reovim_base::editor_globals::set_got_int(false);
                while !reovim_base::editor_globals::got_int() {
                    match flow::reovim_qf_process_line(place, formats, &mut state, &mut fields) {
                        NextLine::Eof => break,
                        NextLine::Failed => {
                            failed = true;
                            break;
                        }
                        NextLine::Added | NextLine::Ignored => {}
                    }
                    crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
                }
                if !failed {
                    if !state.has_file_error() {
                        result = place.with(|list| {
                            list.none_valid = list.index == 0;
                            if list.none_valid {
                                list.select_first();
                            }
                            list.count()
                        });
                    } else {
                        crate::message::emsg_cstr(c"E47: Error while reading errorfile");
                        failed = true;
                    }
                }
            }
            retired::set_format_cache(cached);
            if failed && !adding {
                if let Some(place) = &list {
                    place.with(|list| list.clear());
                }
                stack.count.set((stack.count.get() - 1).max(0));
                stack.current.set((stack.current.get() - 1).max(0));
            }
        }
        if list.is_some_and(|place| stack.is_current(&place)) {
            super::buffer::reovim_qf_buffer_update(stack, old);
        }
        // `state` closes its file/conversion on drop.
        result
    }
}

/// A copy of `entry` for the list of another window, which does not keep its file name.
fn copy_entry(entry: &Entry) -> Entry {
    Entry {
        line: entry.line,
        end_line: entry.end_line,
        buffer: entry.buffer,
        column: entry.column,
        end_column: entry.end_column,
        number: entry.number,
        module: entry.module.clone(),
        filename: None,
        pattern: entry.pattern.clone(),
        text: entry.text.clone(),
        user: if entry.user.kind == 0 {
            HeldValue::default()
        } else {
            HeldValue::copy_of(&entry.user)
        },
        visual: entry.visual,
        kind: entry.kind,
        cleared: false,
        valid: entry.valid,
    }
}

/// Fills the empty list `to` with a copy of `from`, which gets an id of its own.
pub(crate) fn reovim_qf_copy_list(from: &List, to: &mut List) {
    to.kind = from.kind;
    to.none_valid = from.none_valid;
    to.has_user = from.has_user;
    to.set_title(from.title());
    to.context = from.context.as_deref().map(HeldValue::copy_of);
    to.callback = crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_copy(&from.callback);
    to.entries.reserve_exact(from.entries.len());
    for (at, entry) in from.entries().iter().enumerate() {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        to.push(copy_entry(entry));
        if from.current == at {
            to.current = at;
        }
    }
    to.index = from.index;
    to.id = super::next_list_id();
    to.changed = 0;
    if to.none_valid {
        to.select_first();
    }
}
/// Gives the window `to` a copy of the location stack of the window `from`.
pub(crate) fn reovim_qf_copy_stack(from: *mut c_void, to: *mut c_void) {
    // SAFETY: the caller gives two windows, each null or not freed yet.
    let (from, to) = unsafe { (LiveWindow::from_raw(from), LiveWindowMut::from_raw(to)) };
    let (Some(from), Some(mut to)) = (from, to) else {
        return;
    };
    let Some(source) = super::properties::window_stack(from) else {
        return;
    };
    let stack = stacks::new_location(from.read(win::LHISTORY) as i32);
    to.write(stacks::WIN_LLIST, stack.number);
    to.write(win::LHISTORY, i64::from(stack.capacity.get()));
    stack.count.set(source.count.get());
    for index in 0..source.count.get() {
        stack.current.set(index);
        source.with_list(index, |from| {
            stack.with_list(index, |to| reovim_qf_copy_list(from, to))
        });
    }
    stack.current.set(source.current.get());
}

fn next_safe<'a>(
    list: &'a List,
    mut e: EntryNode<'a>,
    index: &mut i32,
    dir: i32,
) -> Option<EntryNode<'a>> {
    let mut i = *index;
    let old = e.buffer();
    loop {
        if i == list.count() {
            return None;
        }
        let next = e.next()?;
        i += 1;
        e = next;
        if (list.none_valid || e.is_valid()) && (dir != 3 || e.buffer() != old) {
            break;
        }
    }
    *index = i;
    Some(e)
}

fn previous_safe<'a>(
    list: &'a List,
    mut e: EntryNode<'a>,
    index: &mut i32,
    dir: i32,
) -> Option<EntryNode<'a>> {
    let mut i = *index;
    let old = e.buffer();
    loop {
        if i == 1 {
            return None;
        }
        let prev = e.prev()?;
        i -= 1;
        e = prev;
        if (list.none_valid || e.is_valid()) && (dir != -3 || e.buffer() != old) {
            break;
        }
    }
    *index = i;
    Some(e)
}

fn nth_valid_safe<'a>(
    list: &'a List,
    mut n: i32,
    dir: i32,
    index: &mut i32,
) -> Result<Option<EntryNode<'a>>, ()> {
    let mut e = EntryNode::at(list.entries(), list.current);
    let mut i = list.index;
    let mut error = true;
    while n != 0 {
        n = n.wrapping_sub(1);
        let old = e;
        let old_index = i;
        e = match e {
            Some(node) if dir == 1 || dir == 3 => next_safe(list, node, &mut i, dir),
            Some(node) => previous_safe(list, node, &mut i, dir),
            None => None,
        };
        if e.is_none() {
            e = old;
            i = old_index;
            if error {
                return Err(());
            }
            break;
        }
        error = false;
    }
    *index = i;
    Ok(e)
}

/// The entry with number `n`, or the nearest one, and its number in `index`.
fn nth_safe<'a>(list: &'a List, n: i32, index: &mut i32) -> Option<EntryNode<'a>> {
    let entries = list.entries();
    let count = list.count();
    let (mut at, mut i) = (list.current as i32, list.index);
    let distance = n.abs_diff(i);
    if distance > 1 {
        if n < i && n.abs_diff(1) < distance {
            (at, i) = (0, 1);
        } else if n > i && n.abs_diff(count) < distance {
            (at, i) = (count - 1, count);
        }
    }
    // As many steps as there are entries on that side.
    let steps = if n < i {
        -(i - n.max(1)).clamp(0, at)
    } else {
        (n.min(count) - i).clamp(0, (count - 1 - at).max(0))
    };
    *index = i + steps;
    EntryNode::at(entries, (at + steps) as usize)
}

/// Resolves an entry in `list` relative to `dir`/`n` and writes the resolved 1-based index into
/// `index`. Returns `Err(())` when no more matching items exist (`E553`).
pub(super) fn resolve_entry<'a>(
    list: &'a List,
    n: i32,
    dir: i32,
    index: &mut i32,
) -> Result<Option<EntryNode<'a>>, ()> {
    let mut e = EntryNode::at(list.entries(), list.current);
    let mut i = list.index;
    if dir != 0 {
        e = nth_valid_safe(list, n, dir, &mut i)?;
    } else if n != 0 {
        e = nth_safe(list, n, &mut i);
    }
    *index = i;
    Ok(e)
}

/// The place of the entry with number `n`, or of the nearest one, and its number in `index`.
pub(crate) fn reovim_qf_nth_entry(list: &List, n: i32, index: &mut i32) -> Option<usize> {
    nth_safe(list, n, index).map(EntryNode::place)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quickfix::ListContents;

    fn make_entry(buffer: i32, line: i32, valid: bool) -> Entry {
        Entry {
            line,
            buffer,
            column: 1,
            valid,
            ..Entry::default()
        }
    }

    #[test]
    fn quickfix_navigation_traverses_valid_files_and_nth() {
        let list = List::from(ListContents {
            id: 1,
            entries: vec![
                make_entry(1, 10, true),
                make_entry(1, 20, false),
                make_entry(2, 30, true),
            ],
            index: 1,
            ..ListContents::default()
        });
        let first = EntryNode::at(list.entries(), 0).unwrap();
        let mut idx = 1;
        let next = next_safe(&list, first, &mut idx, 1).unwrap();
        assert_eq!(next.line(), 30);
        assert_eq!(idx, 3);

        let prev = previous_safe(&list, next, &mut idx, -1).unwrap();
        assert_eq!(prev.line(), 10);
        assert_eq!(idx, 1);

        // nth_safe jumps directly to 3rd entry
        let mut nth_idx = 0;
        let third = nth_safe(&list, 3, &mut nth_idx).unwrap();
        assert_eq!(third.line(), 30);
        assert_eq!(nth_idx, 3);

        // Before the first and after the last entry is the nearest one.
        assert_eq!(nth_safe(&list, -7, &mut nth_idx).unwrap().line(), 10);
        assert_eq!(nth_idx, 1);
        assert_eq!(nth_safe(&list, 9, &mut nth_idx).unwrap().line(), 30);
        assert_eq!(nth_idx, 3);

        // nth_valid_safe forward 1 from e1 lands on e3; backward from e1 errors (E553)
        let mut v_idx = 0;
        assert_eq!(
            nth_valid_safe(&list, 1, 1, &mut v_idx)
                .unwrap()
                .unwrap()
                .line(),
            30
        );
        assert_eq!(v_idx, 3);
        assert!(nth_valid_safe(&list, 1, -1, &mut v_idx).is_err());
    }
}
