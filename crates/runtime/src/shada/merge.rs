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
            marks: core::array::from_fn(|_| Entry::empty()),
            changes: core::array::from_fn(|_| Entry::empty()),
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
            globals: core::array::from_fn(|_| Entry::empty()),
            numbered: core::array::from_fn(|_| Entry::empty()),
            registers: core::array::from_fn(|_| Entry::empty()),
            jumps: core::array::from_fn(|_| Entry::empty()),
            jumps_size: 0,
            search: Entry::empty(),
            substitute: Entry::empty(),
            replacement: Entry::empty(),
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
    // SAFETY: Caller supplies marks with valid NUL-terminated filenames.
    unsafe { CStr::from_ptr(a.filename.cast()) == CStr::from_ptr(b.filename.cast()) }
}
fn newer(target: &mut Entry, source: Entry) {
    if target.is_empty() || target.timestamp < source.timestamp {
        *target = source;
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
unsafe fn merge_local(w: &mut WriterState, entry: Entry, part: &mut [u8]) {
    // SAFETY: Caller supplies a valid local-mark `entry` on the main thread.
    unsafe {
        let Some(&m) = entry.mark() else {
            return;
        };
        let fname_cstr = CStr::from_ptr(m.filename.cast());
        if reovim_shada_removable(fname_cstr, part) {
            return;
        }
        let file = file_marks(&mut w.files, fname_cstr.to_bytes());
        file.timestamp = file.timestamp.max(entry.timestamp);
        if matches!(entry.data, EntryData::Change(_)) {
            merge_jump(&mut file.changes, &mut file.count, entry, false);
            return;
        }
        let Some(index) = local_index(m.name) else {
            file.extra.push(entry);
            return;
        };
        let target = &mut file.marks[index];
        if !target.is_empty() {
            if target.timestamp >= entry.timestamp {
                return;
            }
        } else {
            let mut buf = *crate::startup::globals_retired::firstbuf
                .get()
                .cast::<Native>();
            while !buf.is_null() {
                let path = read::<*mut u8>(buf, retired::io().fullname);
                if !path.is_null() && path_fnamecmp(m.filename, path) == 0 {
                    let mut fm = empty_editor_mark();
                    let found = mark_get(
                        buf,
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<Native>(),
                        &raw mut fm,
                        0,
                        i32::from(m.name),
                    );
                    if !found.is_null() && (*found).timestamp >= entry.timestamp {
                        return;
                    }
                }
                buf = read(buf, retired::snapshots().next);
            }
        }
        *target = entry;
    }
}
unsafe fn merge_jump(list: &mut [Entry; 100], length: &mut usize, entry: Entry, check_file: bool) {
    // SAFETY: Caller supplies mark entries with valid NUL-terminated filenames when `check_file` is set.
    unsafe {
        let Some(&em) = entry.mark() else {
            return;
        };
        let mut i = *length as i32;
        while i > 0 {
            let old = &list[i as usize - 1];
            if old.timestamp <= entry.timestamp {
                if let Some(&om) = old.mark()
                    && same_position(om, em)
                    && (!check_file || same_file(om, em))
                {
                    i = -1;
                }
                break;
            }
            i -= 1;
        }
        if let Some(pos) = marklist_insert_slot(list, *length, i as isize) {
            list[pos] = entry;
            *length = (*length + 1).min(100);
        }
    }
}
unsafe fn merge_numbered(list: &mut [Entry; 10], entry: Entry) {
    // SAFETY: Caller supplies global-mark entries with valid NUL-terminated filenames.
    unsafe {
        let Some(&em) = entry.mark() else {
            return;
        };
        for i in (0..10).rev() {
            let old = &list[i];
            let EntryData::GlobalMark(om) = old.data else {
                continue;
            };
            if old.timestamp == entry.timestamp
                && old.extra.is_null()
                && entry.extra.is_null()
                && same_position(om, em)
                && same_file(om, em)
            {
                return;
            }
            if old.timestamp >= entry.timestamp {
                if i < 9 {
                    replace_numbered_mark(list, i + 1, entry);
                }
                return;
            }
        }
        replace_numbered_mark(list, 0, entry);
    }
}
pub(super) fn reovim_shada_read_when_writing(
    fp: &mut File,
    flags: u32,
    limit: usize,
    w: &mut WriterState,
    out: &mut Packer,
    part: &mut [u8],
) -> i32 {
    let mut result = 0;
    loop {
        let mut e = Entry::empty();
        match reovim_shada_read_next_item(fp, &mut e, flags, limit) {
            Status::Finished | Status::ReadError => return result,
            Status::NotShaDa => return 1,
            Status::Malformed => continue,
            Status::Success => {}
        }
        // SAFETY: `e` was just decoded by `reovim_shada_read_next_item` on the main thread.
        unsafe {
            match &e.data {
                EntryData::Empty => {}
                EntryData::Header(_) | EntryData::Buffers(_) => std::process::abort(),
                EntryData::Unknown { .. } => {
                    result = reovim_shada_pack_entry(out, &mut e, 0);
                }
                EntryData::Search(s) => {
                    let sub = s.substitute;
                    let slot = if sub {
                        &mut w.substitute
                    } else {
                        &mut w.search
                    };
                    if !(slot.is_empty()
                        && search_pattern_cleared(sub)
                        && get_search_pattern_timestamp(sub) >= e.timestamp)
                    {
                        newer(slot, e);
                    }
                }
                EntryData::Substitution(_) => newer(&mut w.replacement, e),
                EntryData::History(h) => {
                    let k = h.kind as usize;
                    if let Some(history) = w.histories.get_mut(k) {
                        if history.list.limit != 0 {
                            reovim_shada_hms_insert(history, e, true);
                        }
                    } else {
                        result = reovim_shada_pack_entry(out, &mut e, 0);
                    }
                }
                EntryData::Register(r) => {
                    let name = r.name;
                    let idx = (retired::snapshots().reg_index)(i32::from(name));
                    if let Some(slot) = w.registers.get_mut(idx as usize) {
                        if slot.is_empty()
                            && let Some(reg) =
                                reovim_edit::input::register::reovim_op_reg_get(name as i8)
                                    .cast::<crate::value::abi_types::YankRegister>()
                                    .as_ref()
                            && (reg.lines.is_null()
                                || reg.count == 0
                                || reg.count == 1 && reg.motion == 0 && (*reg.lines).size == 0)
                            && reg.timestamp >= e.timestamp
                        {
                            continue;
                        }
                        newer(slot, e);
                    } else {
                        result = reovim_shada_pack_entry(out, &mut e, 0);
                    }
                }
                EntryData::Variable(v) => {
                    let key = CStr::from_ptr(v.name.cast()).to_bytes();
                    if !w.variables.contains(key) {
                        result = reovim_shada_pack_entry(out, &mut e, 0);
                    }
                }
                EntryData::GlobalMark(m) => {
                    let name = m.name;
                    if name.is_ascii_digit() {
                        merge_numbered(&mut w.numbered, e);
                    } else if name.is_ascii_uppercase() {
                        let idx = usize::from(name - b'A');
                        if !(w.globals[idx].is_empty()
                            && (*crate::startup::globals_retired::namedfm
                                .get()
                                .cast::<[ExtendedMark; 36]>())[idx]
                                .mark
                                .timestamp
                                >= e.timestamp)
                        {
                            newer(&mut w.globals[idx], e);
                        }
                    } else {
                        result = reovim_shada_pack_entry(out, &mut e, 0);
                    }
                }
                EntryData::Jump(_) => merge_jump(&mut w.jumps, &mut w.jumps_size, e, true),
                EntryData::LocalMark(_) | EntryData::Change(_) => merge_local(w, e, part),
            }
        }
    }
}
