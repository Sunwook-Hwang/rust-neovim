//! Merge previously serialized records against current timestamps when writing a ShaDa file.
use super::{history::*, pack::*, parse::reovim_shada_read_next_item, snapshots::*, *};
use crate::{
    allocation::{xcalloc, xrealloc},
    event::packer::Buffer as Packer,
    maps::{self, Map, Set},
    upcalls_l5_edit::reovim_upcall_l5e_m_get as mark_get,
    value::abi_types::ExtendedMark,
};
use core::mem;

#[repr(C)]
pub(super) struct FileMarks {
    pub marks: [Entry; 29],
    pub changes: [Entry; 100],
    pub count: usize,
    pub extra: *mut Entry,
    pub extra_count: usize,
    pub timestamp: u64,
}
pub(super) struct WriterState {
    pub histories: [Merger; 5],
    pub globals: [Entry; 26],
    pub numbered: [Entry; 10],
    pub registers: [Entry; 37],
    pub jumps: [Entry; 100],
    pub jumps_size: usize,
    pub search: Entry,
    pub substitute: Entry,
    pub replacement: Entry,
    pub variables: Set,
    pub files: Map,
}
impl WriterState {
    pub(super) fn new_zeroed(variables: Set, files: Map) -> Self {
        Self {
            histories: core::array::from_fn(|_| Merger::default()),
            globals: [Entry::zeroed(); 26],
            numbered: [Entry::zeroed(); 10],
            registers: [Entry::zeroed(); 37],
            jumps: [Entry::zeroed(); 100],
            jumps_size: 0,
            search: Entry::zeroed(),
            substitute: Entry::zeroed(),
            replacement: Entry::zeroed(),
            variables,
            files,
        }
    }
}
use crate::paths::retired::entry_path_fnamecmp as path_fnamecmp;
use crate::upcalls_l3::{
    reovim_upcall_l3_get_search_pattern_timestamp as get_search_pattern_timestamp,
    reovim_upcall_l3_search_pattern_cleared as search_pattern_cleared,
};
fn same_position(a: Mark, b: Mark) -> bool {
    a.position[..2] == b.position[..2]
}
unsafe fn same_file(a: Mark, b: Mark) -> bool {
    unsafe { CStr::from_ptr(a.filename.cast()) == CStr::from_ptr(b.filename.cast()) }
}
unsafe fn newer(target: *mut Entry, source: &mut Entry) {
    unsafe {
        if (*target).kind != 0 {
            if (*target).timestamp >= source.timestamp {
                reovim_shada_free_shada_entry(source);
                return;
            }
            reovim_shada_free_shada_entry(target);
        }
        target.write(*source);
    }
}
pub(super) fn local_index(name: u8) -> Option<usize> {
    match name {
        b'a'..=b'z' => Some(usize::from(name - b'a')),
        b'"' => Some(26),
        b'^' => Some(27),
        b'.' => Some(28),
        _ => None,
    }
}
pub(super) unsafe fn file_marks(files: *mut Map, name: *mut u8) -> (*mut *mut u8, *mut FileMarks) {
    unsafe {
        let mut key = ptr::null_mut();
        let mut new = false;
        let empty: Native = ptr::null_mut();
        let size = size_of::<Native>();
        let slot = maps::reovim_map_put_ref(
            files,
            (&raw const name).cast(),
            size,
            2,
            size,
            (&raw const empty).cast(),
            &raw mut key,
            &raw mut new,
        )
        .cast::<*mut FileMarks>();
        if new {
            *key.cast::<*mut u8>() = xstrdup(name);
        }
        if (*slot).is_null() {
            *slot = xcalloc(1, size_of::<FileMarks>()).cast();
        }
        (key.cast(), *slot)
    }
}
unsafe fn merge_local(w: &mut WriterState, entry: &mut Entry, part: *mut u8) {
    unsafe {
        let m = entry.data.mark;
        if reovim_shada_removable(m.filename, part) {
            reovim_shada_free_shada_entry(entry);
            return;
        }
        let (key, file) = file_marks(&raw mut w.files, m.filename);
        let file = &mut *file;
        file.timestamp = file.timestamp.max(entry.timestamp);
        if entry.kind == 11 {
            merge_jump(&mut file.changes, &mut file.count, entry, false);
            return;
        }
        let Some(index) = local_index(m.name) else {
            file.extra_count += 1;
            file.extra = xrealloc(file.extra.cast(), file.extra_count * size_of::<Entry>()).cast();
            file.extra.add(file.extra_count - 1).write(*entry);
            return;
        };
        let target = &mut file.marks[index];
        if target.kind != 0 {
            if target.timestamp >= entry.timestamp {
                reovim_shada_free_shada_entry(entry);
                return;
            }
            if target.owned {
                if *key == target.data.mark.filename {
                    *key = m.filename;
                }
                reovim_shada_free_shada_entry(target);
            }
        } else {
            let mut buf = *crate::startup::globals_retired::firstbuf
                .get()
                .cast::<Native>();
            while !buf.is_null() {
                let path = read::<*mut u8>(buf, retired::io().fullname);
                if !path.is_null() && path_fnamecmp(m.filename, path) == 0 {
                    let mut fm = MaybeUninit::uninit();
                    let found = mark_get(
                        buf,
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<Native>(),
                        fm.as_mut_ptr(),
                        0,
                        i32::from(m.name),
                    );
                    if !found.is_null() && (*found).timestamp >= entry.timestamp {
                        reovim_shada_free_shada_entry(entry);
                        return;
                    }
                }
                buf = read(buf, retired::snapshots().next);
            }
        }
        *target = *entry
    }
}
unsafe fn merge_jump(
    list: &mut [Entry; 100],
    length: &mut usize,
    entry: &mut Entry,
    check_file: bool,
) {
    unsafe {
        let mut i = *length as i32;
        while i > 0 {
            let old = &list[i as usize - 1];
            if old.timestamp <= entry.timestamp {
                if same_position(old.data.mark, entry.data.mark)
                    && (!check_file || same_file(old.data.mark, entry.data.mark))
                {
                    i = -1;
                }
                break;
            }
            i -= 1;
        }
        if i > 0 && *length == 100 {
            reovim_shada_free_shada_entry(&mut list[0]);
        }
        i = reovim_shada_marklist_insert(
            list.as_mut_ptr().cast(),
            size_of::<Entry>(),
            *length as i32,
            i,
        );
        if i < 0 {
            reovim_shada_free_shada_entry(entry);
        } else {
            list[i as usize] = *entry;
            *length = (*length + 1).min(100);
        }
    }
}
unsafe fn merge_numbered(list: &mut [Entry; 10], entry: &mut Entry) {
    unsafe {
        for i in (0..10).rev() {
            let old = &list[i];
            if old.kind != 7 {
                continue;
            }
            if old.timestamp == entry.timestamp
                && old.extra.is_null()
                && entry.extra.is_null()
                && same_position(old.data.mark, entry.data.mark)
                && same_file(old.data.mark, entry.data.mark)
            {
                reovim_shada_free_shada_entry(entry);
                return;
            }
            if old.timestamp >= entry.timestamp {
                if i == 9 {
                    reovim_shada_free_shada_entry(entry);
                } else {
                    reovim_shada_replace_numbered_mark(list.as_mut_ptr(), i + 1, entry);
                }
                return;
            }
        }
        reovim_shada_replace_numbered_mark(list.as_mut_ptr(), 0, entry);
    }
}
pub(super) unsafe extern "C" fn reovim_shada_read_when_writing(
    fp: *mut File,
    flags: u32,
    limit: usize,
    w: &mut WriterState,
    out: &mut Packer,
    part: *mut u8,
) -> i32 {
    unsafe {
        let mut result = 0;
        loop {
            let mut e: Entry = mem::zeroed();
            match reovim_shada_read_next_item(fp, &raw mut e, flags, limit) {
                Status::Finished | Status::ReadError => return result,
                Status::NotShaDa => return 1,
                Status::Malformed => continue,
                Status::Success => {}
            }
            match e.kind {
                0 => {}
                1 | 9 => std::process::abort(),
                -1 => result = reovim_shada_pack_pfreed_entry(out, &raw mut e, 0),
                2 => {
                    let sub = e.data.search.substitute;
                    let slot = if sub {
                        &mut w.substitute
                    } else {
                        &mut w.search
                    };
                    if slot.kind == 0
                        && search_pattern_cleared(sub)
                        && get_search_pattern_timestamp(sub) >= e.timestamp
                    {
                        reovim_shada_free_shada_entry(&mut e);
                    } else {
                        newer(slot, &mut e);
                    }
                }
                3 => newer(&mut w.replacement, &mut e),
                4 => {
                    let k = e.data.history.kind as usize;
                    if let Some(history) = w.histories.get_mut(k) {
                        if history.list.limit != 0 {
                            reovim_shada_hms_insert(history, &raw const e, true);
                        } else {
                            reovim_shada_free_shada_entry(&mut e);
                        }
                    } else {
                        result = reovim_shada_pack_pfreed_entry(out, &raw mut e, 0);
                    }
                }
                5 => {
                    let name = e.data.reg.name;
                    let idx = (retired::snapshots().reg_index)(i32::from(name));
                    if let Some(slot) = w.registers.get_mut(idx as usize) {
                        if slot.kind == 0
                            && let Some(reg) =
                                reovim_edit::input::register::reovim_op_reg_get(name as i8)
                                    .cast::<crate::value::abi_types::YankRegister>()
                                    .as_ref()
                            && (reg.lines.is_null()
                                || reg.count == 0
                                || reg.count == 1 && reg.motion == 0 && (*reg.lines).size == 0)
                            && reg.timestamp >= e.timestamp
                        {
                            reovim_shada_free_shada_entry(&mut e);
                            continue;
                        }
                        newer(slot, &mut e);
                    } else {
                        result = reovim_shada_pack_pfreed_entry(out, &raw mut e, 0);
                    }
                }
                6 => {
                    let key = e.data.variable.name;
                    if !maps::reovim_set_has(
                        &raw mut w.variables,
                        (&raw const key).cast(),
                        size_of::<Native>(),
                        2,
                    ) {
                        result = reovim_shada_pack_entry(out, &raw const e, 0);
                    }
                    reovim_shada_free_shada_entry(&mut e);
                }
                7 => {
                    let name = e.data.mark.name;
                    if name.is_ascii_digit() {
                        merge_numbered(&mut w.numbered, &mut e);
                    } else if name.is_ascii_uppercase() {
                        let idx = usize::from(name - b'A');
                        if w.globals[idx].kind == 0
                            && (*crate::startup::globals_retired::namedfm
                                .get()
                                .cast::<[ExtendedMark; 36]>())[idx]
                                .mark
                                .timestamp
                                >= e.timestamp
                        {
                            reovim_shada_free_shada_entry(&mut e);
                        } else {
                            newer(&mut w.globals[idx], &mut e);
                        }
                    } else {
                        result = reovim_shada_pack_pfreed_entry(out, &raw mut e, 0);
                    }
                }
                8 => merge_jump(&mut w.jumps, &mut w.jumps_size, &mut e, true),
                10 | 11 => merge_local(w, &mut e, part),
                _ => std::process::abort(),
            }
        }
    }
}
