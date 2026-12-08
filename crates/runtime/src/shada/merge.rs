//! Merge previously serialized records against current timestamps when writing a ShaDa file.
use super::{history::*, pack::*, parse::reovim_shada_read_next_item, snapshots::*, *};
use crate::{
    event::packer::Buffer as Packer, upcalls_l5_edit::reovim_upcall_l5e_m_get as mark_get,
    value::abi_types::ExtendedMark,
};
use std::collections::{HashMap, HashSet};

pub(super) struct FileMarks {
    pub marks: [Entry; 29],
    pub changes: [Entry; 100],
    pub count: usize,
    pub extra: Vec<Entry>,
    pub timestamp: u64,
}
impl Default for FileMarks {
    fn default() -> Self {
        Self {
            marks: [Entry::zeroed(); 29],
            changes: [Entry::zeroed(); 100],
            count: 0,
            extra: Vec::new(),
            timestamp: 0,
        }
    }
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
    pub variables: HashSet<Box<[u8]>>,
    pub files: HashMap<Box<[u8]>, FileMarks>,
}
impl WriterState {
    pub(super) fn new() -> Self {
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
            variables: HashSet::new(),
            files: HashMap::new(),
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
pub(super) fn file_marks<'a>(
    files: &'a mut HashMap<Box<[u8]>, FileMarks>,
    name: &[u8],
) -> &'a mut FileMarks {
    if !files.contains_key(name) {
        files.insert(name.into(), FileMarks::default());
    }
    files.get_mut(name).unwrap()
}
unsafe fn merge_local(w: &mut WriterState, entry: &mut Entry, part: *mut u8) {
    // SAFETY: Caller supplies a valid local-mark `entry` and scratch `part` buffer on the main thread.
    unsafe {
        let m = entry.data.mark;
        if reovim_shada_removable(m.filename, part) {
            reovim_shada_free_shada_entry(entry);
            return;
        }
        let fname_bytes = CStr::from_ptr(m.filename.cast()).to_bytes();
        let file = file_marks(&mut w.files, fname_bytes);
        file.timestamp = file.timestamp.max(entry.timestamp);
        if entry.kind == 11 {
            merge_jump(&mut file.changes, &mut file.count, entry, false);
            return;
        }
        let Some(index) = local_index(m.name) else {
            file.extra.push(*entry);
            return;
        };
        let target = &mut file.marks[index];
        if target.kind != 0 {
            if target.timestamp >= entry.timestamp {
                reovim_shada_free_shada_entry(entry);
                return;
            }
            if target.owned {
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
            let mut e = Entry::zeroed();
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
                    let key = CStr::from_ptr(e.data.variable.name.cast()).to_bytes();
                    if !w.variables.contains(key) {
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
