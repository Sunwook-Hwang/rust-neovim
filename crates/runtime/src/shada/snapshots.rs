//! Prepare marks, search patterns, registers and the list of persisted buffers.
use super::{history::*, *};
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_e_get_globvar_ht as get_globvar_ht,
    reovim_upcall_l4e_e_var_flavour as var_flavour,
};
use crate::upcalls_l5_edit::{
    reovim_upcall_l5e_m_cleanup_jumplist as cleanup_jumplist,
    reovim_upcall_l5e_m_jumplist_iter as mark_jumplist_iter,
    reovim_upcall_l5e_m_setpcmark as setpcmark,
};
use crate::{
    allocation::xmalloc,
    maps::{self, Map, Set},
    os_time::reovim_os_time as os_time,
    storage::buffer::{bt_quickfix, bt_terminal},
    upcalls_l5_input::reovim_upcall_l5i_reg_op_global_iter,
    value::{DictItem, Value, mbyte::Position, tv_copy, window::frame::direct::buflist_findnr},
};
use core::mem::offset_of;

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
pub(super) unsafe extern "C" fn reovim_shada_find_buffer(
    cache: *mut Map,
    filename: *const u8,
) -> Native {
    unsafe {
        let mut allocated = ptr::null_mut();
        let mut created = false;
        let empty: Native = ptr::null_mut();
        let slot = maps::reovim_map_put_ref(
            cache,
            (&raw const filename).cast(),
            PTR,
            2,
            PTR,
            (&raw const empty).cast(),
            &raw mut allocated,
            &raw mut created,
        )
        .cast::<Native>();
        if created {
            *allocated.cast::<*mut u8>() = xstrdup(filename);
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
            *slot = buf;
        }
        *slot
    }
}
pub(super) extern "C" fn reovim_shada_marks_equal(a: Position, b: Position) -> bool {
    a.line == b.line && a.col == b.col
}
pub(super) unsafe extern "C" fn reovim_shada_marklist_insert(
    jumps: *mut u8,
    stride: usize,
    len: i32,
    mut idx: i32,
) -> i32 {
    unsafe {
        if len == 100 && idx == 0 {
            return -1;
        }
        if len == 100 && idx > 0 {
            idx -= 1;
            if idx > 0 {
                ptr::copy(jumps.add(stride), jumps, stride * idx as usize);
            }
        } else if idx >= 0 && idx < len {
            let slot = jumps.add(idx as usize * stride);
            ptr::copy(slot, slot.add(stride), (len - idx) as usize * stride);
        }
        idx
    }
}
pub(super) unsafe extern "C" fn reovim_shada_compare_file_marks(
    a: *const Native,
    b: *const Native,
) -> i32 {
    unsafe {
        let offset = retired::snapshots().timestamp;
        match read::<u64>(*b, offset).cmp(&read::<u64>(*a, offset)) {
            core::cmp::Ordering::Less => -1,
            core::cmp::Ordering::Equal => 0,
            core::cmp::Ordering::Greater => 1,
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_ignore_buf(buf: Native, set: *mut Set) -> bool {
    unsafe {
        let h = retired::snapshots();
        buf.is_null()
            || read::<Native>(buf, retired::io().fullname).is_null()
            || read::<i32>(buf, h.listed) == 0 && read::<bool>(buf, h.initialized)
            || bt_quickfix(buf)
            || bt_terminal(buf)
            || maps::reovim_set_has(set, (&raw const buf).cast(), PTR, POINTER_KEY)
    }
}
pub(super) unsafe extern "C" fn reovim_shada_get_buflist(set: *mut Set) -> Entry {
    unsafe {
        let h = retired::snapshots();
        let limit = reovim_get_shada_parameter(b'%' as i32);
        let eligible = |buf| !reovim_shada_ignore_buf(buf, set) && read::<i32>(buf, h.listed) != 0;
        let mut count = 0;
        let mut buf = *crate::startup::globals_retired::firstbuf
            .get()
            .cast::<Native>();
        while !buf.is_null() {
            if eligible(buf) && (limit < 0 || count < limit as usize) {
                count += 1
            }
            buf = read(buf, h.next);
        }
        let stamp = os_time();
        let items = xmalloc(count * size_of::<Buffer>()).cast::<Buffer>();
        let mut index = 0;
        buf = *crate::startup::globals_retired::firstbuf
            .get()
            .cast::<Native>();
        while index < count && !buf.is_null() {
            if eligible(buf) {
                items.add(index).write(Buffer {
                    pos: read(buf, h.cursor),
                    filename: read(buf, retired::io().fullname),
                    extra: read(buf, h.additional),
                });
                index += 1;
            }
            buf = read(buf, h.next);
        }
        Entry {
            kind: 9,
            owned: false,
            timestamp: stamp,
            extra: ptr::null_mut(),
            data: Data {
                buffers: Buffers { count, items },
            },
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_add_search_pattern(
    out: *mut Entry,
    get: unsafe extern "C" fn(*mut Pattern),
    substitute: bool,
    last_search: bool,
    highlighted: bool,
) {
    unsafe {
        let mut pat = MaybeUninit::uninit();
        get(pat.as_mut_ptr());
        let pat = pat.assume_init();
        if !pat.text.is_null() {
            let last = substitute ^ last_search;
            out.write(Entry {
                kind: 2,
                owned: false,
                timestamp: pat.timestamp,
                extra: pat.extra,
                data: Data {
                    search: Search {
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
                    },
                },
            });
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_initialize_registers(regs: *mut Entry, limit: i32) {
    unsafe {
        let mut iter = ptr::null();
        loop {
            let mut r = MaybeUninit::<crate::value::abi_types::YankRegister>::uninit();
            let mut name = 0;
            let mut unnamed = false;
            iter = reovim_upcall_l5i_reg_op_global_iter(
                iter,
                &raw mut name,
                r.as_mut_ptr().cast(),
                &raw mut unnamed,
            );
            if name == 0 {
                break;
            }
            let reg = r.assume_init();
            if limit < 0 || reg.count <= limit as usize {
                let index = (retired::snapshots().reg_index)(i32::from(name));
                regs.add(index as usize).write(Entry {
                    kind: 5,
                    owned: false,
                    timestamp: reg.timestamp,
                    extra: reg.additional,
                    data: Data {
                        reg: Register {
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
                        },
                    },
                });
            }
            if iter.is_null() {
                break;
            }
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_replace_numbered_mark(
    marks: *mut Entry,
    idx: usize,
    entry: *const Entry,
) {
    unsafe {
        reovim_shada_free_shada_entry(marks.add(9));
        for i in idx..9 {
            let m = &mut *marks.add(i);
            if m.kind == 7 {
                m.data.mark.name = b'1' + i as u8;
            }
        }
        ptr::copy(marks.add(idx), marks.add(idx + 1), 9 - idx);
        marks.add(idx).write(*entry);
        (*marks.add(idx)).data.mark.name = b'0' + idx as u8;
    }
}
pub(super) unsafe extern "C" fn reovim_shada_find_removable_bufs(set: *mut Set, part: *mut u8) {
    unsafe {
        let mut buf = *crate::startup::globals_retired::firstbuf
            .get()
            .cast::<Native>();
        while !buf.is_null() {
            let name = read::<*mut u8>(buf, retired::io().fullname);
            if !name.is_null() && reovim_shada_removable(name, part) {
                maps::reovim_set_put(
                    set,
                    (&raw const buf).cast(),
                    PTR,
                    POINTER_KEY,
                    ptr::null_mut(),
                );
            }
            buf = read(buf, retired::snapshots().next);
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_init_jumps(out: *mut Entry, set: *mut Set) -> usize {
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
            let mut mark = MaybeUninit::uninit();
            iter = mark_jumplist_iter(
                iter,
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Native>(),
                mark.as_mut_ptr(),
            );
            let fm = mark.assume_init();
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
                    out.add(count).write(Entry {
                        kind: 8,
                        owned: false,
                        timestamp: fm.mark.timestamp,
                        extra: fm.mark.additional,
                        data: Data {
                            mark: Mark {
                                name: 0,
                                position: [pos.line, pos.col, pos.extra],
                                filename: name,
                            },
                        },
                    });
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
