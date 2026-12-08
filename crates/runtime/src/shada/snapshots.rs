//! Prepare marks, search patterns, registers and the list of persisted buffers.
use super::{history::*, *};
use crate::upcalls_l5_edit::{
    reovim_upcall_l5e_m_cleanup_jumplist as cleanup_jumplist,
    reovim_upcall_l5e_m_setpcmark as setpcmark,
};
use crate::{
    os_time::reovim_os_time as os_time,
    storage::buffer::{bt_quickfix, bt_terminal},
    upcalls_l5_input::reovim_upcall_l5i_reg_op_global_iter,
    value::{DictItem, Value, mbyte::Position, tv_copy, window::frame::direct::buflist_findnr},
};
use core::mem::offset_of;
use reovim_edit::value::marks::direct::mark_jumplist_iter;
use reovim_expr::value::expression::evaluator::{
    parser::direct::var_flavour, vars::get_globvar_ht,
};
use std::collections::{HashMap, HashSet};

#[repr(C)]
pub(super) struct Layout {
    pub(super) next: usize,
    pub(super) listed: usize,
    pub(super) initialized: usize,
    pub(super) cursor: usize,
    pub(super) additional: usize,
    pub(super) timestamp: usize,
    pub(super) jumplist: usize,
    pub(super) jump_count: usize,
    pub(super) reg_index: fn(i32) -> i32,
}
#[repr(C)]
#[derive(Default)]
pub(super) struct PatternOffset {
    pub(super) direction: u8,
    pub(super) line: bool,
    pub(super) end: bool,
    pub(super) offset: i64,
}
#[repr(C)]
pub(super) struct Pattern {
    pub(super) text: *mut u8,
    pub(super) len: usize,
    pub(super) magic: bool,
    pub(super) no_smartcase: bool,
    pub(super) timestamp: u64,
    pub(super) offset: PatternOffset,
    pub(super) extra: Native,
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            text: ptr::null_mut(),
            len: 0,
            magic: false,
            no_smartcase: false,
            timestamp: 0,
            offset: PatternOffset::default(),
            extra: ptr::null_mut(),
        }
    }
}

impl Pattern {
    /// Snapshot the current editor search or substitute pattern.
    pub(super) unsafe fn current(substitute: bool) -> Self {
        let mut pat = Self::default();
        // SAFETY: Main-thread read of the active search/substitute pattern into a valid `Pattern` slot.
        unsafe {
            if substitute {
                crate::upcalls_l3::reovim_upcall_l3_get_substitute_pattern((&raw mut pat).cast());
            } else {
                crate::upcalls_l3::reovim_upcall_l3_get_search_pattern((&raw mut pat).cast());
            }
        }
        pat
    }
}
use crate::paths::retired::entry_path_fnamecmp as path_fnamecmp;
use reovim_state::foundations::hashtab_retired::HASH_REMOVED as hash_removed;
const PTR: usize = size_of::<Native>();
const POINTER_KEY: u32 = (PTR == 8) as u32;
pub(super) unsafe extern "C" fn reovim_shada_var_shada_iter(
    iter: *const c_void,
    name: *mut *const u8,
    out: *mut Value,
    flavour: i32,
) -> *const c_void {
    unsafe {
        let table = &*get_globvar_ht();
        let begin = table.array;
        let end = begin.add(table.mask + 1);
        let next = |mut at: *mut crate::hashtab::HashItem| {
            while at != end {
                let key = (*at).key;
                if !key.is_null()
                    && key != &raw const hash_removed
                    && var_flavour(key) & flavour != 0
                {
                    break;
                }
                at = at.add(1);
            }
            at
        };
        let at = if iter.is_null() {
            next(begin)
        } else {
            iter.cast_mut().cast()
        };
        if at == end {
            *name = ptr::null();
            return ptr::null();
        }
        let key = (*at).key;
        *name = key;
        let item = key.sub(offset_of!(DictItem, key)).cast::<DictItem>();
        tv_copy(&raw const (*item).value, out);
        let remaining = next(at.add(1));
        if remaining == end {
            ptr::null()
        } else {
            remaining.cast()
        }
    }
}
pub(super) unsafe fn reovim_shada_find_buffer(
    cache: &mut HashMap<Box<[u8]>, Native>,
    filename: *const u8,
) -> Native {
    // SAFETY: Caller provides a valid NUL-terminated `filename` on the main thread.
    unsafe {
        let key = CStr::from_ptr(filename.cast()).to_bytes();
        if let Some(&buf) = cache.get(key) {
            return buf;
        }
        let mut buf = *crate::startup::globals_retired::firstbuf
            .get()
            .cast::<Native>();
        while !buf.is_null() {
            let path = read::<*mut u8>(buf, retired::io().fullname);
            if !path.is_null() && path_fnamecmp(filename, path) == 0 {
                break;
            }
            buf = read(buf, retired::snapshots().next);
        }
        cache.insert(key.into(), buf);
        buf
    }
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
pub(super) unsafe fn reovim_shada_ignore_buf(buf: Native, set: &HashSet<usize>) -> bool {
    // SAFETY: Caller passes null or a valid live `buf_T*` on the main thread.
    unsafe {
        let h = retired::snapshots();
        buf.is_null()
            || read::<Native>(buf, retired::io().fullname).is_null()
            || read::<i32>(buf, h.listed) == 0 && read::<bool>(buf, h.initialized)
            || bt_quickfix(buf)
            || bt_terminal(buf)
            || set.contains(&(buf as usize))
    }
}
pub(super) unsafe fn reovim_shada_get_buflist(set: &HashSet<usize>) -> (u64, Vec<Buffer>) {
    // SAFETY: Main-thread traversal of the global `firstbuf` linked list.
    unsafe {
        let h = retired::snapshots();
        let limit = reovim_get_shada_parameter(b'%' as i32);
        let eligible = |buf| !reovim_shada_ignore_buf(buf, set) && read::<i32>(buf, h.listed) != 0;
        let stamp = os_time();
        let mut items = Vec::new();
        let mut buf = *crate::startup::globals_retired::firstbuf
            .get()
            .cast::<Native>();
        while !buf.is_null() {
            if eligible(buf) {
                if limit >= 0 && items.len() >= limit as usize {
                    break;
                }
                items.push(Buffer {
                    pos: read(buf, h.cursor),
                    filename: read(buf, retired::io().fullname),
                    extra: read(buf, h.additional),
                });
            }
            buf = read(buf, h.next);
        }
        (stamp, items)
    }
}
pub(super) unsafe fn reovim_shada_add_search_pattern(
    out: &mut Entry,
    substitute: bool,
    last_search: bool,
    highlighted: bool,
) {
    // SAFETY: Main-thread snapshot of the active search or substitute pattern.
    unsafe {
        let pat = Pattern::current(substitute);
        if !pat.text.is_null() {
            let last = substitute ^ last_search;
            *out = Entry {
                owned: false,
                timestamp: pat.timestamp,
                extra: pat.extra,
                data: EntryData::Search(Search {
                    fields: 0,
                    magic: pat.magic,
                    smartcase: !pat.no_smartcase,
                    has_offset: !substitute && pat.offset.line,
                    at_end: !substitute && pat.offset.end,
                    last,
                    substitute,
                    highlight: last && highlighted,
                    backward: !substitute && pat.offset.direction == b'?',
                    offset: if substitute { 0 } else { pat.offset.offset },
                    pattern: ApiString {
                        data: pat.text,
                        size: CStr::from_ptr(pat.text.cast()).count_bytes(),
                    },
                }),
            };
        }
    }
}
pub(super) unsafe fn reovim_shada_initialize_registers(regs: &mut [Entry; 37], limit: i32) {
    // SAFETY: Main-thread iteration over global yank registers.
    unsafe {
        let mut iter = ptr::null();
        loop {
            let mut reg = crate::value::abi_types::YankRegister {
                lines: ptr::null_mut(),
                count: 0,
                motion: 0,
                width: 0,
                timestamp: 0,
                additional: ptr::null_mut(),
            };
            let mut name = 0;
            let mut unnamed = false;
            iter = reovim_upcall_l5i_reg_op_global_iter(
                iter,
                &raw mut name,
                (&raw mut reg).cast(),
                &raw mut unnamed,
            );
            if name == 0 {
                break;
            }
            if limit < 0 || reg.count <= limit as usize {
                let index = (retired::snapshots().reg_index)(i32::from(name)) as usize;
                regs[index] = Entry {
                    owned: false,
                    timestamp: reg.timestamp,
                    extra: reg.additional,
                    data: EntryData::Register(Register {
                        name,
                        kind: reg.motion,
                        contents: reg.lines,
                        unnamed,
                        count: reg.count,
                        width: if reg.motion == 2 {
                            reg.width as usize
                        } else {
                            0
                        },
                    }),
                };
            }
            if iter.is_null() {
                break;
            }
        }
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
pub(super) unsafe fn reovim_shada_find_removable_bufs(set: &mut HashSet<usize>, part: *mut u8) {
    // SAFETY: Main-thread traversal over the global buffer list with valid scratch `part`.
    unsafe {
        let mut buf = *crate::startup::globals_retired::firstbuf
            .get()
            .cast::<Native>();
        while !buf.is_null() {
            let name = read::<*mut u8>(buf, retired::io().fullname);
            if !name.is_null() && reovim_shada_removable(name, part) {
                set.insert(buf as usize);
            }
            buf = read(buf, retired::snapshots().next);
        }
    }
}
pub(super) unsafe fn reovim_shada_init_jumps(
    out: &mut [Entry; 100],
    set: &HashSet<usize>,
) -> usize {
    // SAFETY: Main-thread traversal of current window's jumplist.
    unsafe {
        setpcmark();
        cleanup_jumplist(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<Native>(),
            false,
        );
        let mut count = 0;
        let mut iter = ptr::null();
        loop {
            let mut fm = empty_extended_mark();
            iter = mark_jumplist_iter(
                iter,
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Native>(),
                &raw mut fm,
            );
            let pos = fm.mark.position;
            if pos.line == 0 {
                let h = retired::snapshots();
                let mut buf = [0u8; 128];
                let len = crate::message::format_into_stack_buf(
                    &mut buf,
                    format_args!(
                        "ShaDa: mark lnum zero (ji:{:p}, js:{:p}, len:{})",
                        iter,
                        (*crate::startup::globals_retired::curwin
                            .get()
                            .cast::<Native>())
                        .cast::<u8>()
                        .add(h.jumplist),
                        read::<i32>(
                            *crate::startup::globals_retired::curwin
                                .get()
                                .cast::<Native>(),
                            h.jump_count
                        ),
                    ),
                );
                crate::message::siemsg_bytes(&buf[..len]);
            } else {
                let name = if fm.mark.number == 0 {
                    fm.name
                } else {
                    let buf = buflist_findnr(fm.mark.number);
                    if reovim_shada_ignore_buf(buf, set) {
                        ptr::null_mut()
                    } else {
                        read(buf, retired::io().fullname)
                    }
                };
                if !name.is_null() {
                    out[count] = Entry {
                        owned: false,
                        timestamp: fm.mark.timestamp,
                        extra: fm.mark.additional,
                        data: EntryData::Jump(Mark {
                            name: 0,
                            position: [pos.line, pos.col, pos.extra],
                            filename: name,
                        }),
                    };
                    count += 1;
                }
            }
            if iter.is_null() {
                break;
            }
        }
        count
    }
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
            owned: false,
            timestamp: ts,
            data: EntryData::GlobalMark(Mark {
                name: b'0',
                position: [ts as i32, 0, 0],
                filename: ptr::null_mut(),
            }),
            extra: ptr::null_mut(),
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
