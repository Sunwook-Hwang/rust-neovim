//! Prepare marks, search patterns, registers and the list of persisted buffers.
use super::{history::*, parse::dupz_bytes, *};
use crate::upcalls_l5_edit::{
    reovim_upcall_l5e_m_cleanup_jumplist as cleanup_jumplist,
    reovim_upcall_l5e_m_setpcmark as setpcmark,
};
use crate::{
    search::patterns::state::remembered_pattern,
    storage::buffer::{BufferTypeKind, buffer_type_live},
    upcalls_l5_input::reovim_upcall_l5i_reg_op_global_iter,
    value::{DictItem, Value, mbyte::Position, tv_copy, window::frame::direct::buflist_findnr},
};
use core::mem::offset_of;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::jump_list::Jump;
use reovim_base::typed_refs::{BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, buf};
use reovim_expr::value::expression::evaluator::{
    parser::direct::var_flavour, vars::get_globvar_ht,
};
use std::collections::{HashMap, HashSet};

#[repr(C)]
pub(super) struct Layout {
    pub(super) next: usize,
    pub(super) listed: usize,
    pub(super) initialized: usize,
    pub(super) additional: usize,
    pub(super) timestamp: usize,
    pub(super) reg_index: fn(i32) -> i32,
}
use crate::paths::retired::entry_path_fnamecmp as path_fnamecmp;
use crate::value::control::clear::tv_clear;
use reovim_state::foundations::hashtab_retired::HASH_REMOVED as hash_removed;

/// Iterate global variables matching `flavour`, passing each `(name, copied_value)` to `f`.
/// Stops early if `f` returns `false`, always clearing the temporary `Value` copy.
pub(super) fn for_each_shada_var(flavour: i32, mut f: impl FnMut(&CStr, &Value) -> bool) -> bool {
    // SAFETY: Main-thread traversal of the global variable hash table `get_globvar_ht()`.
    unsafe {
        let table = &*get_globvar_ht();
        let entries = core::slice::from_raw_parts(table.array, table.mask + 1);
        for entry in entries {
            let key = entry.key;
            if key.is_null() || key == &raw const hash_removed || var_flavour(key) & flavour == 0 {
                continue;
            }
            let item = key.sub(offset_of!(DictItem, key)).cast::<DictItem>();
            let mut val = empty_value();
            tv_copy(&raw const (*item).value, &raw mut val);
            let keep_going = f(CStr::from_ptr(key.cast()), &val);
            tv_clear(&raw mut val);
            if !keep_going {
                return false;
            }
        }
        true
    }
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
        let path = buf.read(buf::FULL_NAME);
        // SAFETY: `filename` and non-null `buf::FULL_NAME` are valid NUL-terminated paths on the main thread.
        if !path.is_null() && unsafe { path_fnamecmp(filename.as_ptr().cast(), path) } == 0 {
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
    buf.read(buf::FULL_NAME).is_null()
        || (buf.read(buf::LISTED) == 0 && buf.read(buf::OPTIONS_INITIALIZED))
        || buffer_type_live(buf, BufferTypeKind::Quickfix)
        || buffer_type_live(buf, BufferTypeKind::Terminal)
        || set.contains(&(buf.as_ptr() as usize))
}
pub(super) fn reovim_shada_get_buflist(set: &HashSet<usize>) -> (u64, Vec<Buffer>) {
    const LAST_CURSOR: FieldOffset<BufferTag, [i32; 3]> =
        FieldOffset::new(crate::value::window::BUFFER_LAST_CURSOR);
    const ADDITIONAL: FieldOffset<BufferTag, Native> =
        FieldOffset::new(crate::value::window::BUFFER_ADDITIONAL);
    let limit = reovim_get_shada_parameter(i32::from(b'%'));
    let stamp = now_timestamp();
    let mut items = Vec::new();
    for buf in crate::value::window::host::buffers_live_iter() {
        if !reovim_shada_ignore_buf(Some(buf), set) && buf.read(buf::LISTED) != 0 {
            if limit >= 0 && items.len() >= limit as usize {
                break;
            }
            items.push(Buffer {
                pos: buf.read(LAST_CURSOR),
                filename: buf.read(buf::FULL_NAME),
                extra: buf.read(ADDITIONAL),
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
    // The slot keeps the text and the extra keys while the entry borrows them.
    let pat = remembered_pattern(substitute);
    if let Some(text) = &pat.text {
        let lent = pat.as_c_layout();
        let last = substitute ^ last_search;
        *out = Entry {
            owned: false,
            timestamp: pat.timestamp,
            extra: lent.additional,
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
                pattern: ApiString {
                    data: lent.pattern,
                    size: text.as_cstr().count_bytes(),
                },
            }),
        };
    }
}
pub(super) fn reovim_shada_initialize_registers(regs: &mut [Entry; 37], limit: i32) {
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
pub(super) fn reovim_shada_find_removable_bufs(set: &mut HashSet<usize>, part: &mut [u8]) {
    for buf in crate::value::window::host::buffers_live_iter() {
        let name = buf.read(buf::FULL_NAME);
        if !name.is_null() {
            // SAFETY: `LiveBuffer` guarantees non-null `FULL_NAME` is NUL-terminated.
            let name_cstr = unsafe { CStr::from_ptr(name.cast()) };
            if reovim_shada_removable(name_cstr, part) {
                set.insert(buf.as_ptr() as usize);
            }
        }
    }
}
pub(super) fn reovim_shada_init_jumps(out: &mut [Entry; 100], set: &HashSet<usize>) -> usize {
    let Some(window) = crate::value::window::host::curwin_id() else {
        return 0;
    };
    // SAFETY: the current window is live.
    unsafe {
        setpcmark();
        cleanup_jumplist(window.as_ptr(), false);
    }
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
        // Only what is not the buffer's own name has to be copied for the writer.
        let from = jump.from_shada.as_deref();
        let filename = if jump.file == 0 {
            jump.name().map(|name| (true, dupz_bytes(name.to_bytes())))
        } else {
            BufferNumber::from(jump.file)
                .get()
                .filter(|&buf| !reovim_shada_ignore_buf(Some(buf), set))
                .map(|buf| match from {
                    Some(_) => (true, dupz_bytes(buf.read_cstr_bytes(buf::FULL_NAME))),
                    None => (false, buf.read(buf::FULL_NAME)),
                })
        };
        let Some((owned, filename)) = filename else {
            continue;
        };
        out[count] = Entry {
            owned,
            timestamp: jump.timestamp,
            extra: from
                .and_then(|from| from.extra.as_ref())
                .map_or(ptr::null_mut(), |extra| {
                    dupz_bytes(&extra.to_bytes()).cast()
                }),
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
            "ShaDa: mark lnum zero (ji:{:p}, js:{:p}, len:{})",
            jumps.get(i + 1).map_or(ptr::null(), ptr::from_ref),
            jumps.as_ptr(),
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
