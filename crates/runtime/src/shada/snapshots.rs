//! Prepare marks, search patterns, registers and the list of persisted buffers.
use super::{history::*, *};
use crate::{
    format::printf::address_text,
    search::patterns::state::remembered_pattern,
    value::{DictItem, Value, mbyte::Position, window::frame::direct::buflist_findnr},
};
use core::mem::offset_of;
use reovim_base::buffer_marks::BufferMark;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::jump_list::Jump;
use reovim_base::registers::{self, Slot};
use reovim_base::typed_refs::{
    BufferTag, BufferTypeKind, FieldOffset, LiveBuffer, LiveBufferMut, buf,
};
use reovim_expr::value::expression::evaluator::{
    parser::classify_variable_bytes, vars::global_variables,
};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[repr(C)]
pub(super) struct Layout {
    pub(super) next: usize,
    pub(super) listed: usize,
    pub(super) initialized: usize,
    pub(super) timestamp: usize,
    pub(super) reg_index: fn(i32) -> i32,
}

/// Gives `f` the name and a copy of each global variable that `flavour` asks for, until it returns
/// false. They are collected first: an error message about one can run a script that changes `g:`.
pub(super) fn for_each_shada_var(flavour: i32, mut f: impl FnMut(Rc<CStr>, Value) -> bool) -> bool {
    let variables: Vec<Variable> = global_variables()
        .items()
        .filter(|(item, _)| classify_variable_bytes(item.name_bytes()) & flavour != 0)
        .map(|(item, _)| Variable {
            name: item.name().into(),
            value: item.value.duplicate(),
        })
        .collect();
    variables.into_iter().all(|mut variable| {
        let value = core::mem::replace(&mut variable.value, empty_value());
        f(Rc::clone(&variable.name), value)
    })
}
/// The buffer of each file that was asked for. It lives as long as the read, and the buffer list in
/// a file runs autocommands: a buffer is kept by its number.
#[derive(Default)]
pub(super) struct FileBuffers {
    known: HashMap<Box<[u8]>, BufferNumber>,
    /// The marks of a file mostly follow each other: its name is compared before one is looked up.
    last: (Vec<u8>, BufferNumber),
}
impl FileBuffers {
    /// The buffer of the file `name`.
    pub(super) fn find<'a>(&mut self, name: &CStr) -> Option<LiveBufferMut<'a>> {
        let (last, buffer) = &mut self.last;
        if last != name.to_bytes() {
            *buffer = reovim_shada_find_buffer(&mut self.known, name);
            last.clear();
            last.extend_from_slice(name.to_bytes());
        }
        buffer.get_mut()
    }
}
fn reovim_shada_find_buffer(
    cache: &mut HashMap<Box<[u8]>, BufferNumber>,
    filename: &CStr,
) -> BufferNumber {
    let key = filename.to_bytes();
    if let Some(&buf) = cache.get(key) {
        return buf;
    }
    let mut found = BufferNumber::NONE;
    for buf in crate::value::window::host::buffers_live_iter() {
        if let Some(path) = buf.read_cstr(buf::FULL_NAME)
            && crate::same_name(filename, &path)
        {
            found = BufferNumber::of(buf);
            break;
        }
    }
    cache.insert(key.into(), found);
    found
}
pub(super) fn reovim_shada_marks_equal(a: Position, b: Position) -> bool {
    a.line == b.line && a.col == b.col
}

/// Shifts `list` to open a slot for inserting a mark/jump at `idx` (within capacity `list.len()`).
/// Returns the destination index to write into, or `None` if the entry should be dropped
/// (`idx < 0` or the list is already at capacity and `idx == 0`).
pub(super) fn marklist_insert_slot<T>(list: &mut [T], len: usize, idx: isize) -> Option<usize> {
    if idx < 0 {
        return None;
    }
    let cap = list.len();
    let mut pos = idx as usize;
    if len == cap {
        if pos == 0 {
            return None;
        }
        pos -= 1;
        if pos > 0 {
            list[0..=pos].rotate_left(1);
        }
        Some(pos)
    } else {
        if pos < len {
            list[pos..=len].rotate_right(1);
        }
        Some(pos)
    }
}
pub(super) fn reovim_shada_ignore_buf(buf: Option<LiveBuffer<'_>>, set: &HashSet<usize>) -> bool {
    let Some(buf) = buf else {
        return true;
    };
    buf.text_ptr(buf::FULL_NAME).is_null()
        || (buf.read(buf::LISTED) == 0 && buf.read(buf::OPTIONS_INITIALIZED))
        || buf.has_type(BufferTypeKind::Quickfix)
        || buf.has_type(BufferTypeKind::Terminal)
        || set.contains(&(buf.as_ptr() as usize))
}
pub(super) fn reovim_shada_get_buflist(set: &HashSet<usize>) -> (u64, Vec<Buffer>) {
    let limit = reovim_get_shada_parameter(i32::from(b'%'));
    let stamp = now_timestamp();
    let mut items = Vec::new();
    for buf in crate::value::window::host::buffers_live_iter() {
        if !reovim_shada_ignore_buf(Some(buf), set) && buf.read(buf::LISTED) != 0 {
            if limit >= 0 && items.len() >= limit as usize {
                break;
            }
            let last = buf.mark_position(BufferMark::LAST_CURSOR);
            items.push(Buffer {
                pos: [last.line, last.col, last.extra],
                filename: text_until_nul(&buf.read_cstr_bytes(buf::FULL_NAME)),
                extra: buf.listed_extra(),
            });
        }
    }
    (stamp, items)
}
pub(super) fn reovim_shada_add_search_pattern(
    out: &mut Entry,
    substitute: bool,
    last_search: bool,
    highlighted: bool,
) {
    let pat = remembered_pattern(substitute);
    if let Some(text) = &pat.text {
        let last = substitute ^ last_search;
        *out = Entry {
            timestamp: pat.timestamp,
            extra: pat.extra.clone(),
            data: EntryData::Search(Search {
                fields: 0,
                magic: pat.magic,
                smartcase: !pat.no_scs,
                has_offset: !substitute && pat.offset.line,
                at_end: !substitute && pat.offset.end,
                last,
                substitute,
                highlight: last && highlighted,
                backward: !substitute && pat.offset.dir == b'?',
                offset: if substitute { 0 } else { pat.offset.amount },
                pattern: text.as_cstr().to_bytes().into(),
            }),
        };
    }
}
pub(super) fn reovim_shada_initialize_registers(regs: &mut [Entry; 37], limit: i32) {
    for slot in (0..Slot::OWN).filter_map(Slot::at) {
        let reg = registers::get(slot);
        if reg.is_empty() || (limit >= 0 && reg.lines().len() > limit as usize) {
            continue;
        }
        let timestamp = reg.timestamp;
        let extra = reg.extra().cloned();
        let kind = reg.motion;
        let width = if reg.motion == 2 {
            reg.width as usize
        } else {
            0
        };
        regs[slot.index()] = Entry {
            timestamp,
            extra,
            data: EntryData::Register(Register {
                name: slot.name(),
                kind,
                lines: RegisterLines::Borrowed(reg),
                unnamed: registers::previous() == Some(slot),
                width,
            }),
        };
    }
}
pub(super) fn replace_numbered_mark(marks: &mut [Entry; 10], idx: usize, mut entry: Entry) {
    for (i, m) in marks[idx..9].iter_mut().enumerate() {
        if let EntryData::GlobalMark(mark) = &mut m.data {
            mark.name = b'1' + (idx + i) as u8;
        }
    }
    marks[idx..10].rotate_right(1);
    if let EntryData::GlobalMark(mark) = &mut entry.data {
        mark.name = b'0' + idx as u8;
    }
    marks[idx] = entry;
}
pub(super) fn reovim_shada_find_removable_bufs(set: &mut HashSet<usize>, part: &mut [u8]) {
    for buf in crate::value::window::host::buffers_live_iter() {
        if let Some(name_cstr) = buf.read_cstr(buf::FULL_NAME)
            && reovim_shada_removable(&name_cstr, part)
        {
            set.insert(buf.as_ptr() as usize);
        }
    }
}
pub(super) fn reovim_shada_init_jumps(out: &mut [Entry; 100], set: &HashSet<usize>) -> usize {
    let Some(win_ref) = crate::value::window::host::curwin_live().map(|w| w.raw()) else {
        return 0;
    };
    reovim_edit::value::marks::reovim_setpcmark();
    reovim_edit::value::marks::reovim_cleanup_jumplist(win_ref, false);
    let Some(window) = crate::value::window::host::curwin_id() else {
        return 0;
    };
    let jumps = window.with_jumps(|jumps| jumps.clone());
    let jumps = jumps.jumps();
    if jumps.is_empty() {
        zero_line_error(jumps, 0);
    }
    let mut count = 0;
    for (i, jump) in jumps.iter().enumerate() {
        if jump.position.line == 0 {
            zero_line_error(jumps, i);
            continue;
        }
        let filename = if jump.file == 0 {
            jump.name().map(Rc::from)
        } else {
            BufferNumber::from(jump.file)
                .get()
                .filter(|&buf| !reovim_shada_ignore_buf(Some(buf), set))
                .map(|buf| text_until_nul(&buf.read_cstr_bytes(buf::FULL_NAME)))
        };
        let Some(filename) = filename else {
            continue;
        };
        out[count] = Entry {
            timestamp: jump.timestamp,
            extra: jump.from_shada.as_ref().and_then(|from| from.extra.clone()),
            data: EntryData::Jump(Mark {
                name: 0,
                position: [jump.position.line, jump.position.col, jump.position.extra],
                filename,
            }),
        };
        count += 1;
    }
    count
}

fn zero_line_error(jumps: &[Jump], i: usize) {
    let mut buf = [0u8; 128];
    let len = crate::message::format_into_stack_buf(
        &mut buf,
        format_args!(
            "ShaDa: mark lnum zero (ji:{}, js:{}, len:{})",
            address_text(
                jumps
                    .get(i + 1)
                    .map_or(0, |jump| ptr::from_ref(jump).addr())
            ),
            address_text(jumps.as_ptr().addr()),
            jumps.len(),
        ),
    );
    crate::message::siemsg_bytes(&buf[..len]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marklist_insert_slot_handles_open_mid_tail_and_full_eviction() {
        let mut arr = [0i32; 4];
        arr[0] = 10;
        arr[1] = 20;
        // Insert in middle (len=2, idx=1)
        assert_eq!(marklist_insert_slot(&mut arr, 2, 1), Some(1));
        arr[1] = 15;
        assert_eq!(&arr[..3], &[10, 15, 20]);

        // Insert at tail (len=3, idx=3)
        assert_eq!(marklist_insert_slot(&mut arr, 3, 3), Some(3));
        arr[3] = 30;
        assert_eq!(&arr, &[10, 15, 20, 30]);

        // Full list: idx == 0 or negative drops entry
        assert_eq!(marklist_insert_slot(&mut arr, 4, 0), None);
        assert_eq!(marklist_insert_slot(&mut arr, 4, -1), None);

        // Full list: idx == 1 evicts oldest slot 0
        assert_eq!(marklist_insert_slot(&mut arr, 4, 1), Some(0));
        arr[0] = 12;
        assert_eq!(&arr, &[12, 15, 20, 30]);

        // Full list: idx == 3 shifts 1..=2 left into 0..2 and opens slot 2
        assert_eq!(marklist_insert_slot(&mut arr, 4, 3), Some(2));
        arr[2] = 25;
        assert_eq!(&arr, &[15, 20, 25, 30]);

        // Full list: idx == 4 shifts 1..=3 left into 0..3 and opens slot 3
        assert_eq!(marklist_insert_slot(&mut arr, 4, 4), Some(3));
        arr[3] = 40;
        assert_eq!(&arr, &[20, 25, 30, 40]);
    }

    #[test]
    fn replace_numbered_mark_shifts_and_renumbers() {
        let make_mark = |ts: u64| Entry {
            timestamp: ts,
            data: EntryData::GlobalMark(Mark {
                name: b'0',
                position: [ts as i32, 0, 0],
                filename: Rc::default(),
            }),
            extra: None,
        };
        let mut marks: [Entry; 10] = core::array::from_fn(|_| Entry::empty());
        replace_numbered_mark(&mut marks, 0, make_mark(10));
        replace_numbered_mark(&mut marks, 0, make_mark(20));
        replace_numbered_mark(&mut marks, 1, make_mark(15));
        assert_eq!(marks[0].timestamp, 20);
        assert_eq!(marks[0].mark().unwrap().name, b'0');
        assert_eq!(marks[1].timestamp, 15);
        assert_eq!(marks[1].mark().unwrap().name, b'1');
        assert_eq!(marks[2].timestamp, 10);
        assert_eq!(marks[2].mark().unwrap().name, b'2');
        assert!(marks[3].is_empty());
    }
}
