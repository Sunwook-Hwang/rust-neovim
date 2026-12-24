//! Gather editor state, merge on-disk records, and write ShaDa in its established record order.
use super::{history::*, merge::*, pack::*, snapshots::*, *};
use crate::upcalls_l5_edit::{
    reovim_upcall_l5e_m_global_iter as mark_global_iter,
    reovim_upcall_l5e_m_set_last_cursor as set_last_cursor,
};
use crate::{
    allocation::xcalloc,
    decoration::{ApiData, ApiDict, ApiObject, ApiPair},
    environment::identity::os_get_pid,
    event::packer::Buffer as Packer,
    value::{
        Value, abi_types::Mark as EditorMark, control::clear::tv_clear, tv_copy,
        window::frame::direct::buflist_findnr,
    },
};
use reovim_base::typed_refs::{LiveBuffer, LiveWindowMut, buf, win};
use reovim_edit::value::marks::direct::mark_buffer_iter;
use reovim_expr::value::expression::evaluator::{
    direct::get_copy_id,
    gc::direct::{set_ref_in_ht, set_ref_in_list_items},
};
use std::collections::HashSet;
#[repr(C)]
pub(super) struct Layout {
    pub(super) win_next: usize,
    pub(super) win_pos: usize,
    pub(super) changes: usize,
    pub(super) change_count: usize,
}
#[repr(C)]
pub(super) struct Replacement {
    pub text: *mut u8,
    pub timestamp: u64,
    pub extra: Native,
}

impl Default for Replacement {
    fn default() -> Self {
        Self {
            text: ptr::null_mut(),
            timestamp: 0,
            extra: ptr::null_mut(),
        }
    }
}

impl Replacement {
    /// Snapshot the current substitute replacement string.
    pub(super) fn current() -> Self {
        let last = retired_sub_get_replacement();
        Self {
            text: last.sub,
            timestamp: last.timestamp as u64,
            extra: last.additional_data.cast(),
        }
    }
}
use crate::upcalls_l3::reovim_upcall_l3_search_was_last_used as search_was_last_used;
use crate::value::abi_types::longVersion;
use reovim_command::command::ex_cmds_retired::retired_sub_get_replacement;
struct Options {
    limit: usize,
    files: usize,
    global_marks: bool,
    vars: bool,
    reg_lines: i32,
    history: [bool; 5],
}
pub(super) fn walk_windows(mut f: impl FnMut(&mut LiveWindowMut<'_>)) {
    use crate::value::window::host as win_host;
    let curtab_ptr = win_host::curtab_live().map_or(ptr::null_mut(), |t| t.as_ptr());
    let mut tab_opt = win_host::firsttab_live_mut();
    while let Some(mut tp) = tab_opt {
        let mut win_opt = if tp.as_ptr() == curtab_ptr {
            win_host::firstwin_live_mut()
        } else {
            tp.first_win_mut()
        };
        while let Some(mut wp) = win_opt {
            f(&mut wp);
            win_opt = wp.into_next();
        }
        tab_opt = tp.into_next();
    }
}
fn mark_entry(kind: i32, name: u8, fname: *mut u8, m: EditorMark) -> Entry {
    let mark = Mark {
        name,
        filename: fname,
        position: [m.position.line, m.position.col, m.position.extra],
    };
    let data = match kind {
        7 => EntryData::GlobalMark(mark),
        8 => EntryData::Jump(mark),
        10 => EntryData::LocalMark(mark),
        11 => EntryData::Change(mark),
        _ => std::process::abort(),
    };
    Entry {
        owned: false,
        timestamp: m.timestamp,
        extra: m.additional,
        data,
    }
}

/// The last use of a file and its place in the file table.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileAge {
    timestamp: u64,
    index: usize,
}
extern "C" fn compare_file_ages(a: &FileAge, b: &FileAge) -> i32 {
    b.timestamp.cmp(&a.timestamp) as i32
}
/// Sorts the most recently used file first. This is the C library's `qsort`: how it orders files
/// last used in the same second decides which of them `'` in 'shada' keeps, and their order in
/// `:oldfiles`.
fn sort_file_ages(ages: &mut [FileAge]) {
    type Compare<T> = unsafe extern "C" fn(T, T) -> i32;
    // SAFETY: `qsort` hands `compare_file_ages` pointers to elements of `ages`, and a reference has
    // the ABI of a pointer.
    unsafe {
        reovim_base::libc_ext::qsort(
            ages.as_mut_ptr().cast(),
            ages.len(),
            size_of::<FileAge>(),
            core::mem::transmute::<Compare<&FileAge>, Compare<*const c_void>>(compare_file_ages),
        );
    }
}

fn compute_read_when_writing_flags(o: &Options) -> u32 {
    (1 << 2)
        | (1 << 3)
        | (1 << 8)
        | (1 << 12)
        | (u32::from(o.history.contains(&true)) << 4)
        | (u32::from(o.reg_lines != 0) << 5)
        | (u32::from(o.vars) << 6)
        | (u32::from(o.global_marks) << 7)
        | if o.files > 0 {
            (1 << 10) | (1 << 11)
        } else {
            0
        }
}

fn resolve_reg_lines(lt_param: i32, quote_param: i32) -> i32 {
    if lt_param < 0 { quote_param } else { lt_param }
}

fn resolve_history_limit(param: i32, p_hi: i64) -> Option<usize> {
    let n = if param == -1 { p_hi as i32 } else { param };
    (n > 0).then_some(n as usize)
}
fn header(out: &mut Packer, limit: usize) -> bool {
    // SAFETY: Main-thread read of `longVersion`, `p_enc`, `os_get_pid`, and packing into `out`.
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
        let encoding = reovim_base::option_values::ENCODING.read();
        let mut pairs = [
            ApiPair {
                key: s(b"generator"),
                value: string(s(b"nvim")),
            },
            ApiPair {
                key: s(b"version"),
                value: string(cstring(CStr::from_ptr((*longVersion.get()).cast()))),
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
                value: string(cstring(&encoding)),
            },
        ];
        let mut entry = Entry {
            owned: false,
            timestamp: now_timestamp(),
            extra: ptr::null_mut(),
            data: EntryData::Header(ApiDict {
                size: pairs.len(),
                capacity: pairs.len(),
                items: pairs.as_mut_ptr(),
            }),
        };
        reovim_shada_pack_entry(out, &mut entry, 0) != 2
    }
}
fn variable_allowed(v: &Value) -> bool {
    // SAFETY: `v` is a live `Value` on the main thread; dict/list pointers are valid for their discriminant.
    unsafe {
        match v.kind {
            3 | 9 => false,
            5 => {
                let d = v.data.dict;
                let id = get_copy_id();
                set_ref_in_ht(&raw mut (*d).table, id, ptr::null_mut()) || (*d).copy_id != id
            }
            4 => {
                let l = v.data.list;
                let id = get_copy_id();
                set_ref_in_list_items(l, id, ptr::null_mut()) || (*l).copy_id != id
            }
            _ => true,
        }
    }
}
fn write_variables(w: &mut WriterState, out: &mut Packer, limit: usize) -> bool {
    let stamp = now_timestamp();
    for_each_shada_var(4, |name, v| {
        // SAFETY: `v` is a live `Value` copy from `for_each_shada_var` and `name` is NUL-terminated.
        unsafe {
            if variable_allowed(v) {
                let mut copy = empty_value();
                tv_copy(v, &raw mut copy);
                let mut e = Entry {
                    owned: false,
                    timestamp: stamp,
                    extra: ptr::null_mut(),
                    data: EntryData::Variable(Variable {
                        name: name.as_ptr().cast_mut().cast(),
                        value: copy,
                    }),
                };
                let status = reovim_shada_pack_entry(out, &mut e, limit);
                if let EntryData::Variable(var) = &mut e.data {
                    tv_clear(&raw mut var.value);
                }
                if status == 2 {
                    return false;
                }
                if status == 0 {
                    w.variables.insert(name.to_bytes().into());
                }
            }
        }
        true
    })
}
fn capture_globals(w: &mut WriterState, removable: &HashSet<usize>, part: &mut [u8]) {
    // SAFETY: Main-thread iteration over global marks.
    unsafe {
        let mut iter = ptr::null();
        let mut digit = 0;
        loop {
            let mut name = 0;
            let mut fm = empty_extended_mark();
            iter = mark_global_iter(iter, (&raw mut name).cast(), &raw mut fm);
            if name == 0 {
                break;
            }
            let fname = if fm.mark.number == 0 {
                if reovim_shada_removable(CStr::from_ptr(fm.name.cast()), part) {
                    ptr::null_mut()
                } else {
                    fm.name
                }
            } else {
                let b = buflist_findnr(fm.mark.number);
                if b.is_null() || removable.contains(&(b as usize)) {
                    ptr::null_mut()
                } else {
                    read(b, retired::io().fullname)
                }
            };
            if !fname.is_null() {
                let entry = mark_entry(7, name, fname, fm.mark);
                if name.is_ascii_digit() {
                    replace_numbered_mark(&mut w.numbered, digit, entry);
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
fn capture_file(w: &mut WriterState, buf: LiveBuffer<'_>) {
    let fname = buf.read(buf::FULL_NAME);
    let f = w.files.entry(buf.read_cstr_bytes(buf::FULL_NAME));
    f.count = buf.read(buf::CHANGE_COUNT) as usize;
    let changes_ptr = buf.field_ptr(buf::CHANGE_MARKS).cast::<EditorMark>();
    // SAFETY: `buf` is a live buffer on the main thread with `f.count` initialized change marks.
    unsafe {
        let mut iter = ptr::null();
        loop {
            let mut m = empty_editor_mark();
            let mut name = 0;
            iter = mark_buffer_iter(iter, buf.as_ptr(), (&raw mut name).cast(), &raw mut m);
            if name == 0 {
                break;
            }
            f.marks[local_index(name).unwrap()] = mark_entry(10, name, fname, m);
            f.timestamp = f.timestamp.max(m.timestamp);
            if iter.is_null() {
                break;
            }
        }
        let changes = if f.count > 0 && !changes_ptr.is_null() {
            core::slice::from_raw_parts(changes_ptr, f.count)
        } else {
            &[]
        };
        for (slot, &m) in f.changes[..f.count].iter_mut().zip(changes) {
            *slot = mark_entry(11, 0, fname, m);
            f.timestamp = f.timestamp.max(m.timestamp);
        }
    }
}
fn pack_entries(out: &mut Packer, items: &mut [Entry], limit: usize) -> bool {
    for e in items {
        if !e.is_empty() {
            let status = reovim_shada_pack_entry(out, e, limit);
            *e = Entry::empty();
            if status == 2 {
                return false;
            }
        }
    }
    true
}
fn write_records(
    w: &mut WriterState,
    o: &Options,
    out: &mut Packer,
    reader: Option<&mut File>,
    removable: &mut HashSet<usize>,
    part: &mut [u8],
) -> i32 {
    // SAFETY: Main-thread ShaDa gather, merge, and serialization with initialized `WriterState` and `Packer`.
    unsafe {
        walk_windows(|win| set_last_cursor(win.as_ptr()));
        reovim_shada_find_removable_bufs(removable, part);
        if !header(out, o.limit) {
            return 2;
        }
        if has_shada_parameter(b'%') {
            let (timestamp, items) = reovim_shada_get_buflist(removable);
            let mut e = Entry {
                owned: false,
                timestamp,
                extra: ptr::null_mut(),
                data: EntryData::Buffers(items),
            };
            let status = reovim_shada_pack_entry(out, &mut e, 0);
            if status == 2 {
                return 2;
            }
        }
        if o.vars && !write_variables(w, out, o.limit) {
            return 2;
        }
        if o.files > 0 {
            w.jumps_size = reovim_shada_init_jumps(&mut w.jumps, removable);
        }
        if o.history[1] {
            let highlight =
                !reovim_base::editor_globals::no_hlsearch() && !has_shada_parameter(b'h');
            let used = search_was_last_used();
            reovim_shada_add_search_pattern(&mut w.search, false, used, highlight);
            reovim_shada_add_search_pattern(&mut w.substitute, true, used, highlight);
            let r = Replacement::current();
            if !r.text.is_null() {
                w.replacement = Entry {
                    timestamp: r.timestamp,
                    owned: false,
                    extra: r.extra,
                    data: EntryData::Substitution(r.text),
                };
            }
        }
        if o.global_marks {
            capture_globals(w, removable, part);
        }
        if o.reg_lines != 0 {
            reovim_shada_initialize_registers(&mut w.registers, o.reg_lines);
        }
        if o.files > 0 {
            for live_b in crate::value::window::host::buffers_live_iter() {
                if !reovim_shada_ignore_buf(Some(live_b), removable) {
                    capture_file(w, live_b);
                }
            }
        }
        let mut result = 0;
        if let Some(reader) = reader {
            let flags = compute_read_when_writing_flags(o);
            result = reovim_shada_read_when_writing(reader, flags, o.limit, w, out, part);
        }
        let pos = crate::value::window::host::curwin_live().map_or([0; 3], |win| {
            let p = win.read(win::CURSOR);
            [p.line, p.col, p.extra]
        });
        if o.global_marks
            && let Some(curbuf) = curbuf_live()
            && !reovim_shada_ignore_buf(Some(curbuf), removable)
            && pos[0] != 0
        {
            let e = Entry {
                owned: false,
                timestamp: now_timestamp(),
                extra: ptr::null_mut(),
                data: EntryData::GlobalMark(Mark {
                    name: b'0',
                    position: pos,
                    filename: curbuf.read(buf::FULL_NAME),
                }),
            };
            replace_numbered_mark(&mut w.numbered, 0, e);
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
        let files = &mut w.files.files;
        let mut ages: Vec<FileAge> = files
            .iter()
            .enumerate()
            .map(|(index, file)| FileAge {
                timestamp: file.timestamp,
                index,
            })
            .collect();
        sort_file_ages(&mut ages);
        for age in ages.iter().take(o.files) {
            let f = &mut files[age.index];
            if !pack_entries(out, &mut f.marks, o.limit)
                || !pack_entries(out, &mut f.changes[..f.count], o.limit)
            {
                return 2;
            }
            for extra_entry in &mut f.extra {
                if reovim_shada_pack_entry(out, extra_entry, 0) == 2 {
                    return 2;
                }
            }
            f.extra.clear();
        }
        for (idx, &enabled) in o.history.iter().enumerate() {
            if enabled {
                let history = &mut w.histories[idx];
                reovim_shada_hms_insert_whole_neovim_history(history);
                for slot_idx in history.list.ordered_indices() {
                    let entry = history.list.entry_mut(slot_idx);
                    if reovim_shada_pack_entry(out, entry, o.limit) == 2 {
                        return 2;
                    }
                    *entry = Entry::empty();
                }
                if result == 2 {
                    return 2;
                }
            }
        }
        result
    }
}
pub(super) fn reovim_shada_write(
    writer: &mut File,
    reader: Option<&mut File>,
    part: &mut [u8],
) -> i32 {
    let option = |ch: u8| reovim_get_shada_parameter(i32::from(ch));
    let limit = option(b's');
    if limit == 0 {
        return 0;
    }
    let mut o = Options {
        limit: if limit < 0 { 10 } else { limit as usize },
        files: option(b'\'') as usize,
        global_marks: option(b'f') != 0,
        vars: has_shada_parameter(b'!'),
        reg_lines: resolve_reg_lines(option(b'<'), option(b'"')),
        history: [false; 5],
    };
    let mut state = Box::new(WriterState::new());
    let w = &mut *state;
    let mut removable = HashSet::new();
    let p_hi = p_hi_limit();
    for i in 0..5 {
        let param = reovim_get_shada_parameter(reovim_shada_hist_type2char(i as i32));
        if let Some(n) = resolve_history_limit(param, p_hi) {
            o.history[i] = true;
            reovim_shada_hms_init(&mut w.histories[i], i as u8, n, reader.is_some(), false);
        }
    }
    let mut out = reovim_shada_packer_buffer_for_file(writer);
    let result = write_records(w, &o, &mut out, reader, &mut removable, part);
    for (i, &enabled) in o.history.iter().enumerate() {
        if enabled {
            reovim_shada_hms_dealloc(&mut w.histories[i]);
        }
    }
    // SAFETY: `out` is a live file-backed `Packer` whose `flush` callback flushes into `writer`.
    unsafe { (out.flush)(&mut out) };
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_read_when_writing_flags_sets_expected_bits() {
        let minimal = Options {
            limit: 10,
            files: 0,
            global_marks: false,
            vars: false,
            reg_lines: 0,
            history: [false; 5],
        };
        assert_eq!(
            compute_read_when_writing_flags(&minimal),
            (1 << 2) | (1 << 3) | (1 << 8) | (1 << 12)
        );

        let full = Options {
            limit: 10,
            files: 100,
            global_marks: true,
            vars: true,
            reg_lines: 50,
            history: [false, true, false, false, false],
        };
        assert_eq!(
            compute_read_when_writing_flags(&full),
            (1 << 2)
                | (1 << 3)
                | (1 << 4)
                | (1 << 5)
                | (1 << 6)
                | (1 << 7)
                | (1 << 8)
                | (1 << 10)
                | (1 << 11)
                | (1 << 12)
        );
    }

    #[test]
    fn resolve_reg_lines_falls_back_to_quote_when_lt_absent() {
        assert_eq!(resolve_reg_lines(50, 20), 50);
        assert_eq!(resolve_reg_lines(0, 20), 0);
        assert_eq!(resolve_reg_lines(-1, 20), 20);
        assert_eq!(resolve_reg_lines(-1, -1), -1);
    }

    #[test]
    fn resolve_history_limit_uses_p_hi_fallback_and_filters_non_positive() {
        assert_eq!(resolve_history_limit(100, 50), Some(100));
        assert_eq!(resolve_history_limit(0, 50), None);
        assert_eq!(resolve_history_limit(-1, 50), Some(50));
        assert_eq!(resolve_history_limit(-1, 0), None);
        assert_eq!(resolve_history_limit(-1, -5), None);
    }

    #[test]
    fn sort_file_ages_puts_the_last_used_file_first() {
        let age = |timestamp, index| FileAge { timestamp, index };
        let mut ages = [age(10, 0), age(30, 1), age(20, 2)];
        sort_file_ages(&mut ages);
        assert_eq!(ages, [age(30, 1), age(20, 2), age(10, 0)]);
        // Up to six files of the same age keep their order in every C library.
        let mut same = [0, 1, 2, 3, 4, 5].map(|index| age(7, index));
        sort_file_ages(&mut same);
        assert_eq!(same.map(|age| age.index), [0, 1, 2, 3, 4, 5]);
    }
}
