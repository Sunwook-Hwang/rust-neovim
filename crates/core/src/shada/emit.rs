//! Gather editor state, merge on-disk records, and write ShaDa in its established record order.
use super::{history::*, merge::*, pack::*, snapshots::*, *};
use crate::{
    allocation::reovim_xcalloc,
    decoration::{ApiData, ApiDict, ApiObject, ApiPair},
    event::packer::Buffer as Packer,
    garray::ArrayHost,
    hashtab::HashTable,
    maps::{self, Set},
    value::{
        List as ValueList, Value,
        marks::{ExtendedMark, Mark as EditorMark},
    },
};
use core::mem;
#[repr(C)]
struct Layout {
    tab_next: usize,
    tab_first: usize,
    win_next: usize,
    win_pos: usize,
    changes: usize,
    change_count: usize,
}
#[repr(C)]
pub(super) struct Replacement {
    pub text: *mut u8,
    pub timestamp: u64,
    pub extra: Native,
}
unsafe extern "C" {
    static reovim_shada_write_layout: Layout;
    static reovim_array_host: ArrayHost;
    static mut first_tabpage: Native;
    static mut curtab: Native;
    static mut firstwin: Native;
    static mut curwin: Native;
    static mut firstbuf: Native;
    static mut p_hi: i64;
    static mut p_enc: *mut u8;
    static mut longVersion: *mut u8;
    static mut no_hlsearch: bool;
    fn set_last_cursor(win: Native);
    fn os_time() -> u64;
    fn os_get_pid() -> i64;
    fn get_copyID() -> i32;
    fn set_ref_in_ht(ht: *mut HashTable, id: i32, stack: Native) -> bool;
    fn set_ref_in_list_items(l: *mut ValueList, id: i32, stack: Native) -> bool;
    fn tv_clear(v: *mut Value);
    fn tv_copy(src: *const Value, to: *mut Value);
    fn search_was_last_used() -> bool;
    fn get_search_pattern(p: *mut Pattern);
    fn get_substitute_pattern(p: *mut Pattern);
    fn sub_get_replacement(r: *mut Replacement);
    fn mark_global_iter(iter: *const c_void, name: *mut u8, m: *mut ExtendedMark) -> *const c_void;
    fn mark_buffer_iter(
        iter: *const c_void,
        buf: Native,
        name: *mut u8,
        m: *mut EditorMark,
    ) -> *const c_void;
    fn buflist_findnr(num: i32) -> Native;
    fn qsort(
        base: Native,
        length: usize,
        size: usize,
        compare: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
}
struct Options {
    limit: usize,
    files: usize,
    global_marks: bool,
    vars: bool,
    reg_lines: i32,
    history: [bool; 5],
}
pub(super) unsafe fn walk_windows(mut f: impl FnMut(Native)) {
    unsafe {
        let h = &reovim_shada_write_layout;
        let mut tab = first_tabpage;
        while !tab.is_null() {
            let mut win = if tab == curtab {
                firstwin
            } else {
                read(tab, h.tab_first)
            };
            while !win.is_null() {
                f(win);
                win = read(win, h.win_next);
            }
            tab = read(tab, h.tab_next);
        }
    }
}
unsafe fn mark_entry(kind: i32, name: u8, fname: *mut u8, m: EditorMark) -> Entry {
    Entry {
        kind,
        owned: false,
        timestamp: m.timestamp,
        extra: m.additional,
        data: Data {
            mark: Mark {
                name,
                filename: fname,
                position: [m.position.line, m.position.col, m.position.extra],
            },
        },
    }
}
unsafe fn header(out: &mut Packer, limit: usize) -> bool {
    unsafe {
        let s = |data: &[u8]| ApiString {
            data: data.as_ptr().cast_mut(),
            size: data.len(),
        };
        let string = |v| ApiObject {
            kind: 4,
            data: ApiData { string: v },
        };
        let int = |n| ApiObject {
            kind: 2,
            data: ApiData { integer: n },
        };
        let mut pairs = [
            ApiPair {
                key: s(b"generator"),
                value: string(s(b"nvim")),
            },
            ApiPair {
                key: s(b"version"),
                value: string(cstring(longVersion)),
            },
            ApiPair {
                key: s(b"max_kbyte"),
                value: int(limit as i64),
            },
            ApiPair {
                key: s(b"pid"),
                value: int(os_get_pid()),
            },
            ApiPair {
                key: s(b"encoding"),
                value: string(cstring(p_enc)),
            },
        ];
        let entry = Entry {
            kind: 1,
            owned: false,
            timestamp: os_time(),
            extra: ptr::null_mut(),
            data: Data {
                header: ApiDict {
                    size: pairs.len(),
                    capacity: pairs.len(),
                    items: pairs.as_mut_ptr(),
                },
            },
        };
        reovim_shada_pack_entry(out, &raw const entry, 0) != 2
    }
}
unsafe fn variable_allowed(v: &Value) -> bool {
    unsafe {
        match v.kind {
            3 | 9 => false,
            5 => {
                let d = v.data.dict;
                let id = get_copyID();
                set_ref_in_ht(&raw mut (*d).table, id, ptr::null_mut()) || (*d).copy_id != id
            }
            4 => {
                let l = v.data.list;
                let id = get_copyID();
                set_ref_in_list_items(l, id, ptr::null_mut()) || (*l).copy_id != id
            }
            _ => true,
        }
    }
}
unsafe fn write_variables(w: &mut WriterState, out: &mut Packer, limit: usize) -> bool {
    unsafe {
        let stamp = os_time();
        let mut iter = ptr::null();
        loop {
            let mut name = ptr::null();
            let mut v = MaybeUninit::uninit();
            iter = reovim_shada_var_shada_iter(iter, &raw mut name, v.as_mut_ptr(), 4);
            if name.is_null() {
                break;
            }
            let mut v = v.assume_init();
            if variable_allowed(&v) {
                let mut copy = MaybeUninit::uninit();
                tv_copy(&v, copy.as_mut_ptr());
                let mut e = Entry {
                    kind: 6,
                    owned: false,
                    timestamp: stamp,
                    extra: ptr::null_mut(),
                    data: Data {
                        variable: Variable {
                            name: name.cast_mut(),
                            value: copy.assume_init(),
                        },
                    },
                };
                let status = reovim_shada_pack_entry(out, &e, limit);
                tv_clear(&mut v);
                tv_clear(&raw mut e.data.variable.value);
                if status == 2 {
                    return false;
                }
                if status == 0 {
                    maps::reovim_set_put(
                        &raw mut w.variables,
                        (&raw const name).cast(),
                        size_of::<Native>(),
                        2,
                        ptr::null_mut(),
                        &raw const reovim_array_host,
                    );
                }
            } else {
                tv_clear(&mut v);
            }
            if iter.is_null() {
                break;
            }
        }
        true
    }
}
unsafe fn capture_globals(w: &mut WriterState, removable: *mut Set, part: *mut u8) {
    unsafe {
        let mut iter = ptr::null();
        let mut digit = 0;
        loop {
            let mut name = 0;
            let mut fm = MaybeUninit::uninit();
            iter = mark_global_iter(iter, &raw mut name, fm.as_mut_ptr());
            if name == 0 {
                break;
            }
            let fm = fm.assume_init();
            let fname = if fm.mark.number == 0 {
                if reovim_shada_removable(fm.name, part) {
                    ptr::null_mut()
                } else {
                    fm.name
                }
            } else {
                let b = buflist_findnr(fm.mark.number);
                if b.is_null()
                    || maps::reovim_set_has(
                        removable,
                        (&raw const b).cast(),
                        size_of::<Native>(),
                        (size_of::<Native>() == 8) as u32,
                        &raw const reovim_array_host,
                    )
                {
                    ptr::null_mut()
                } else {
                    read(b, reovim_shada_io.fullname)
                }
            };
            if !fname.is_null() {
                let entry = mark_entry(7, name, fname, fm.mark);
                if name.is_ascii_digit() {
                    reovim_shada_replace_numbered_mark(w.numbered.as_mut_ptr(), digit, &entry);
                    digit += 1;
                } else {
                    w.globals[usize::from(name - b'A')] = entry;
                }
            }
            if iter.is_null() {
                break;
            }
        }
    }
}
unsafe fn capture_file(w: &mut WriterState, buf: Native) {
    unsafe {
        let fname = read::<*mut u8>(buf, reovim_shada_io.fullname);
        let (_, file) = file_marks(&raw mut w.files, fname);
        let f = &mut *file;
        let mut iter = ptr::null();
        loop {
            let mut m = MaybeUninit::uninit();
            let mut name = 0;
            iter = mark_buffer_iter(iter, buf, &raw mut name, m.as_mut_ptr());
            if name == 0 {
                break;
            }
            let m = m.assume_init();
            f.marks[local_index(name).unwrap()] = mark_entry(10, name, fname, m);
            f.timestamp = f.timestamp.max(m.timestamp);
            if iter.is_null() {
                break;
            }
        }
        let h = &reovim_shada_write_layout;
        f.count = read::<i32>(buf, h.change_count) as usize;
        let changes = buf.cast::<u8>().add(h.changes).cast::<EditorMark>();
        for i in 0..f.count {
            let m = *changes.add(i);
            f.changes[i] = mark_entry(11, 0, fname, m);
            f.timestamp = f.timestamp.max(m.timestamp);
        }
    }
}
unsafe fn pack_entries(out: &mut Packer, items: &mut [Entry], limit: usize) -> bool {
    unsafe {
        for e in items {
            if e.kind != 0 && reovim_shada_pack_pfreed_entry(out, e, limit) == 2 {
                return false;
            }
        }
        true
    }
}
unsafe extern "C" fn compare(a: *const c_void, b: *const c_void) -> i32 {
    unsafe { reovim_shada_compare_file_marks(a.cast(), b.cast()) }
}
unsafe fn write_records(
    w: &mut WriterState,
    o: &Options,
    out: &mut Packer,
    reader: *mut File,
    removable: *mut Set,
    part: *mut u8,
) -> i32 {
    unsafe {
        walk_windows(|win| set_last_cursor(win));
        reovim_shada_find_removable_bufs(removable, part);
        if !header(out, o.limit) {
            return 2;
        }
        if !reovim_find_shada_parameter(i32::from(b'%')).is_null() {
            let e = reovim_shada_get_buflist(removable);
            let status = reovim_shada_pack_entry(out, &e, 0);
            reovim_xfree(
                e.data.buffers.items.cast(),
                &raw const reovim_allocation_host,
            );
            if status == 2 {
                return 2;
            }
        }
        if o.vars && !write_variables(w, out, o.limit) {
            return 2;
        }
        if o.files > 0 {
            w.jumps_size = reovim_shada_init_jumps(w.jumps.as_mut_ptr(), removable);
        }
        if o.history[1] {
            let highlight = !no_hlsearch && reovim_find_shada_parameter(i32::from(b'h')).is_null();
            let used = search_was_last_used();
            reovim_shada_add_search_pattern(
                &mut w.search,
                get_search_pattern,
                false,
                used,
                highlight,
            );
            reovim_shada_add_search_pattern(
                &mut w.substitute,
                get_substitute_pattern,
                true,
                used,
                highlight,
            );
            let mut r = MaybeUninit::uninit();
            sub_get_replacement(r.as_mut_ptr());
            let r = r.assume_init();
            if !r.text.is_null() {
                w.replacement = Entry {
                    kind: 3,
                    timestamp: r.timestamp,
                    owned: false,
                    extra: r.extra,
                    data: Data {
                        substitution: r.text,
                    },
                };
            }
        }
        if o.global_marks {
            capture_globals(w, removable, part);
        }
        if o.reg_lines != 0 {
            reovim_shada_initialize_registers(w.registers.as_mut_ptr(), o.reg_lines);
        }
        if o.files > 0 {
            let mut b = firstbuf;
            while !b.is_null() {
                if !reovim_shada_ignore_buf(b, removable) {
                    capture_file(w, b);
                }
                b = read(b, reovim_shada_snapshots.next);
            }
        }
        let mut result = 0;
        if !reader.is_null() {
            let flags = (1 << 2)
                | (1 << 3)
                | (1 << 8)
                | (1 << 12)
                | u32::from(o.history.contains(&true)) << 4
                | u32::from(o.reg_lines != 0) << 5
                | u32::from(o.vars) << 6
                | u32::from(o.global_marks) << 7
                | if o.files > 0 {
                    (1 << 10) | (1 << 11)
                } else {
                    0
                };
            result = reovim_shada_read_when_writing(reader, flags, o.limit, w, out, part);
        }
        let pos = read::<[i32; 3]>(curwin, reovim_shada_write_layout.win_pos);
        if o.global_marks && !reovim_shada_ignore_buf(curbuf, removable) && pos[0] != 0 {
            let e = Entry {
                kind: 7,
                owned: false,
                timestamp: os_time(),
                extra: ptr::null_mut(),
                data: Data {
                    mark: Mark {
                        name: b'0',
                        position: pos,
                        filename: read(curbuf, reovim_shada_io.fullname),
                    },
                },
            };
            reovim_shada_replace_numbered_mark(w.numbered.as_mut_ptr(), 0, &e);
        }
        for entries in [
            &mut w.globals[..],
            &mut w.numbered[..],
            &mut w.registers[..],
            &mut w.jumps[..w.jumps_size],
            core::slice::from_mut(&mut w.search),
            core::slice::from_mut(&mut w.substitute),
            core::slice::from_mut(&mut w.replacement),
        ] {
            if !pack_entries(out, entries, o.limit) {
                return 2;
            }
        }
        let count = w.files.set.hash.keys as usize;
        let mut order = Vec::with_capacity(count);
        for i in 0..count {
            order.push(*w.files.values.cast::<*mut FileMarks>().add(i));
        }
        qsort(
            order.as_mut_ptr().cast(),
            order.len(),
            size_of::<*mut FileMarks>(),
            compare,
        );
        for file in order.into_iter().take(o.files) {
            let f = &mut *file;
            if !pack_entries(out, &mut f.marks, o.limit)
                || !pack_entries(out, &mut f.changes[..f.count], o.limit)
            {
                return 2;
            }
            for i in 0..f.extra_count {
                if reovim_shada_pack_pfreed_entry(out, f.extra.add(i), 0) == 2 {
                    return 2;
                }
            }
            reovim_xfree(f.extra.cast(), &raw const reovim_allocation_host);
            f.extra = ptr::null_mut();
        }
        for (idx, &enabled) in o.history.iter().enumerate() {
            if enabled {
                let history = &mut w.histories[idx];
                reovim_shada_hms_insert_whole_neovim_history(history);
                let mut node = history.list.first;
                while !node.is_null() {
                    if reovim_shada_pack_pfreed_entry(out, &raw mut (*node).entry, o.limit) == 2 {
                        return 2;
                    }
                    node = (*node).next;
                }
                if result == 2 {
                    return 2;
                }
            }
        }
        result
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shada_write(
    writer: *mut File,
    reader: *mut File,
    part: *mut u8,
) -> i32 {
    unsafe {
        let option = |ch: u8| reovim_get_shada_parameter(i32::from(ch));
        let limit = option(b's');
        if limit == 0 {
            return 0;
        }
        let mut o = Options {
            limit: if limit < 0 { 10 } else { limit as usize },
            files: option(b'\'') as usize,
            global_marks: option(b'f') != 0,
            vars: !reovim_find_shada_parameter(i32::from(b'!')).is_null(),
            reg_lines: option(b'<'),
            history: [false; 5],
        };
        if o.reg_lines < 0 {
            o.reg_lines = option(b'"');
        }
        let state = reovim_xcalloc(
            1,
            size_of::<WriterState>(),
            &raw const reovim_allocation_host,
        )
        .cast::<WriterState>();
        let w = &mut *state;
        let mut removable: Set = mem::zeroed();
        for i in 0..5 {
            let mut n = reovim_get_shada_parameter(reovim_shada_hist_type2char(i as i32));
            if n == -1 {
                n = p_hi as i32
            }
            if n > 0 {
                o.history[i] = true;
                reovim_shada_hms_init(
                    &mut w.histories[i],
                    i as u8,
                    n as usize,
                    !reader.is_null(),
                    false,
                );
            }
        }
        let mut out = reovim_shada_packer_buffer_for_file(writer);
        let result = write_records(w, &o, &mut out, reader, &mut removable, part);
        for (i, &enabled) in o.history.iter().enumerate() {
            if enabled {
                reovim_shada_hms_dealloc(&mut w.histories[i]);
            }
        }
        for i in 0..w.files.set.hash.keys as usize {
            let key = *w.files.set.keys.cast::<Native>().add(i);
            let val = *w.files.values.cast::<Native>().add(i);
            reovim_xfree(key, &raw const reovim_allocation_host);
            reovim_xfree(val, &raw const reovim_allocation_host);
        }
        maps::reovim_map_destroy(&raw mut w.files, &raw const reovim_array_host);
        maps::reovim_set_destroy(&raw mut removable, &raw const reovim_array_host);
        (out.flush)(&mut out);
        maps::reovim_set_destroy(&raw mut w.variables, &raw const reovim_array_host);
        reovim_xfree(state.cast(), &raw const reovim_allocation_host);
        result
    }
}
