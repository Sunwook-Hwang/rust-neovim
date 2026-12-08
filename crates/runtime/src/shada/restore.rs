//! Restore selected ShaDa records into live editor state with timestamp and ownership checks.
use super::{
    emit::{Replacement, walk_windows},
    history::*,
    parse::reovim_shada_read_next_item,
    snapshots::*,
    *,
};
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_free_fmark as free_fmark;
use crate::{
    options::magic_isset,
    os_time::reovim_os_time as os_time,
    regex::direct::regtilde,
    upcalls_l4_eval::{
        reovim_upcall_l4e_set_no_hlsearch as set_no_hlsearch,
        reovim_upcall_l4e_v_get_list as get_vim_var_list,
    },
    upcalls_l5_input::reovim_upcall_l5i_h_init as init_history,
    value::abi_types::YankRegister,
    value::{
        List,
        abi_types::{ExtendedMark, Mark as EditorMark, MarkView as View},
        mbyte::Position,
        reovim_tv_list_alloc, tv_list_append_allocated_string,
        window::{frame::direct::buflist_setfpos, reovim_buflist_new},
    },
};
use core::mem;
use std::collections::{HashMap, HashSet};
#[repr(C)]
pub(super) struct Layout {
    pub(super) args: usize,
    pub(super) argc: usize,
    pub(super) number: usize,
    pub(super) last_cursor: usize,
    pub(super) changes: usize,
    pub(super) change_count: usize,
    pub(super) jumps: usize,
    pub(super) jump_count: usize,
    pub(super) jump_index: usize,
    pub(super) win_buf: usize,
    pub(super) change_index: usize,
    pub(super) oldfiles: i32,
}
use crate::paths::retired::entry_path_try_shorten_fname as path_try_shorten_fname;
use crate::upcalls_l3::{
    reovim_upcall_l3_get_search_pattern as entry_get_search_pattern,
    reovim_upcall_l3_get_substitute_pattern as entry_get_substitute_pattern,
    reovim_upcall_l3_set_last_used_pattern as set_last_used_pattern,
    reovim_upcall_l3_set_search_pattern as entry_set_search_pattern,
    reovim_upcall_l3_set_substitute_pattern as entry_set_substitute_pattern,
};
use crate::upcalls_l4_eval::reovim_upcall_l4e_sub_set_replacement as retired_sub_set_replacement;
use reovim_command::command::ex_cmds_retired::retired_sub_get_replacement;
use reovim_edit::input::{
    register::{reovim_op_reg_get as op_reg_get_raw, reovim_op_reg_set as op_reg_set},
    reovim_clr_history as clr_history, reovim_hist_get_array as hist_get_array_raw,
};
use reovim_edit::value::marks::direct::{free_xfmark, mark_set_global, mark_set_local};
use reovim_expr::value::expression::evaluator::parser::direct::var_set_global;
unsafe fn get_search_pattern(p: *mut Pattern) {
    unsafe { entry_get_search_pattern(p.cast()) }
}
unsafe fn get_substitute_pattern(p: *mut Pattern) {
    unsafe { entry_get_substitute_pattern(p.cast()) }
}
unsafe fn set_substitute_pattern(p: Pattern) {
    unsafe {
        entry_set_substitute_pattern(mem::transmute::<
            Pattern,
            crate::value::abi_types::SearchPattern,
        >(p))
    }
}
unsafe fn set_search_pattern(p: Pattern) {
    unsafe {
        entry_set_search_pattern(mem::transmute::<
            Pattern,
            crate::value::abi_types::SearchPattern,
        >(p))
    }
}
unsafe fn sub_get_replacement(p: *mut Replacement) {
    unsafe { retired_sub_get_replacement(p.cast()) }
}
unsafe fn sub_set_replacement(p: Replacement) {
    unsafe {
        retired_sub_set_replacement(mem::transmute::<
            Replacement,
            crate::value::abi_types::Replacement,
        >(p))
    }
}
fn position([line, col, extra]: [i32; 3]) -> Position {
    Position { line, col, extra }
}
fn empty_view() -> View {
    View {
        top_offset: i32::MAX,
        skipcol: 0,
    }
}
unsafe fn free<T>(p: *mut T) {
    unsafe { xfree(p.cast()) }
}
unsafe fn search(mut e: Entry, force: bool) {
    // SAFETY: Main-thread search pattern restore; transfers ownership of `pattern` and `extra` when applied.
    unsafe {
        let EntryData::Search(s) = e.data else {
            return;
        };
        if !force {
            let mut current = MaybeUninit::uninit();
            if s.substitute {
                get_substitute_pattern(current.as_mut_ptr())
            } else {
                get_search_pattern(current.as_mut_ptr())
            };
            let pat = current.assume_init();
            if !pat.text.is_null() && pat.timestamp >= e.timestamp {
                return;
            }
        }
        let pat = Pattern {
            text: s.pattern.data,
            len: s.pattern.size,
            magic: s.magic,
            no_smartcase: !s.smartcase,
            timestamp: e.timestamp,
            extra: e.extra,
            offset: PatternOffset {
                direction: if s.backward { b'?' } else { b'/' },
                line: s.has_offset,
                end: s.at_end,
                offset: s.offset,
            },
        };
        e.disarm();
        if s.substitute {
            set_substitute_pattern(pat)
        } else {
            set_search_pattern(pat)
        }
        if s.last {
            set_last_used_pattern(s.substitute);
            set_no_hlsearch(!s.highlight);
        }
    }
}
unsafe fn replacement(mut e: Entry, force: bool) {
    // SAFETY: Main-thread substitute replacement restore; transfers ownership of `text` and `extra` when applied.
    unsafe {
        let EntryData::Substitution(text) = e.data else {
            return;
        };
        if !force {
            let mut p = MaybeUninit::uninit();
            sub_get_replacement(p.as_mut_ptr());
            let p = p.assume_init();
            if !p.text.is_null() && p.timestamp >= e.timestamp {
                return;
            }
        }
        let extra = e.extra;
        e.disarm();
        sub_set_replacement(Replacement {
            text,
            timestamp: e.timestamp,
            extra,
        });
        regtilde(text, i32::from(magic_isset()), false);
    }
}
unsafe fn register(mut e: Entry, force: bool) {
    // SAFETY: Main-thread register restore; transfers ownership of `contents` and `extra` when saved.
    unsafe {
        let EntryData::Register(r) = e.data else {
            return;
        };
        let save = matches!(r.kind, 0..=2)
            && (force
                || op_reg_get_raw(r.name as i8)
                    .cast::<YankRegister>()
                    .as_ref()
                    .is_some_and(|v| v.timestamp < e.timestamp))
            && op_reg_set(
                r.name as i8,
                YankRegister {
                    lines: r.contents,
                    count: r.count,
                    motion: r.kind,
                    width: r.width as i32,
                    timestamp: e.timestamp,
                    additional: e.extra,
                },
                r.unnamed,
            );
        if save {
            e.disarm();
        }
    }
}
unsafe fn global_mark(cache: &mut HashMap<Box<[u8]>, Native>, mut e: Entry, force: bool) {
    // SAFETY: Caller supplies a valid global-mark or jump entry on the main thread.
    unsafe {
        let is_global = matches!(e.data, EntryData::GlobalMark(_));
        let (EntryData::GlobalMark(m) | EntryData::Jump(m)) = &mut e.data else {
            return;
        };
        let layout = retired::restore();
        let buf = reovim_shada_find_buffer(cache, m.filename);
        if !buf.is_null() {
            free(m.filename);
            m.filename = ptr::null_mut();
        }
        let m = *m;
        let fm = ExtendedMark {
            mark: EditorMark {
                position: position(m.position),
                number: if buf.is_null() {
                    0
                } else {
                    read(buf, layout.number)
                },
                timestamp: e.timestamp,
                view: empty_view(),
                additional: e.extra,
            },
            name: m.filename,
        };
        if is_global {
            if mark_set_global(m.name as i8, fm, !force) {
                e.disarm();
            }
            return;
        }
        let list = (*crate::startup::globals_retired::curwin
            .get()
            .cast::<Native>())
        .byte_add(layout.jumps)
        .cast::<ExtendedMark>();
        let count = read::<i32>(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<Native>(),
            layout.jump_count,
        );
        let mut i = count;
        while i > 0 {
            let old = *list.add(i as usize - 1);
            if old.mark.timestamp <= e.timestamp {
                if reovim_shada_marks_equal(old.mark.position, fm.mark.position)
                    && if buf.is_null() {
                        !old.name.is_null()
                            && CStr::from_ptr(fm.name.cast()) == CStr::from_ptr(old.name.cast())
                    } else {
                        fm.mark.number == old.mark.number
                    }
                {
                    i = -1;
                }
                break;
            }
            i -= 1;
        }
        if i > 0 && count == 100 {
            free_xfmark(*list);
        }
        let slice = core::slice::from_raw_parts_mut(list, 100);
        let Some(pos) = marklist_insert_slot(slice, count as usize, i as isize) else {
            return;
        };
        slice[pos] = fm;
        e.disarm();
        let count = (count + 1).min(100);
        write(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<Native>(),
            layout.jump_count,
            count,
        );
        let idx = read::<i32>(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<Native>(),
            layout.jump_index,
        );
        if idx >= i && idx < count {
            write(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Native>(),
                layout.jump_index,
                idx + 1,
            );
        }
    }
}
unsafe fn buffers(mut e: Entry) {
    // SAFETY: Main-thread buffer list restore; transfers `b.extra` to created buffers and drops the rest.
    unsafe {
        let EntryData::Buffers(items) = &mut e.data else {
            return;
        };
        let layout = retired::restore();
        for b in items.iter_mut() {
            let short = path_try_shorten_fname(b.filename);
            let buf = reovim_buflist_new(b.filename, short, 0, 2);
            if !buf.is_null() {
                let m = buf.byte_add(layout.last_cursor).cast::<EditorMark>();
                free_fmark(*m);
                let pos = position(b.pos);
                m.write(EditorMark {
                    position: pos,
                    number: 0,
                    timestamp: os_time(),
                    view: empty_view(),
                    additional: ptr::null_mut(),
                });
                buflist_setfpos(
                    buf,
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<Native>(),
                    pos.line,
                    pos.col,
                    false,
                );
                let offset = retired::snapshots().additional;
                free(read::<Native>(buf, offset));
                write(buf, offset, b.extra);
                b.extra = ptr::null_mut();
            }
        }
    }
}
struct Restore {
    files: HashMap<Box<[u8]>, Native>,
    changed: HashSet<usize>,
    names: HashSet<Box<[u8]>>,
    oldfiles: *mut List,
    get_old: bool,
    marks: bool,
    force: bool,
    histories: [Merger; 5],
}
impl Restore {
    unsafe fn local_mark(&mut self, mut e: Entry) {
        // SAFETY: Caller supplies a valid local-mark or change entry on the main thread.
        unsafe {
            let is_local = matches!(e.data, EntryData::LocalMark(_));
            let (EntryData::LocalMark(m_ref) | EntryData::Change(m_ref)) = &mut e.data else {
                return;
            };
            let layout = retired::restore();
            let name = m_ref.filename;
            let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
            if self.get_old && self.names.insert(name_bytes.into()) {
                let saved = if self.marks {
                    xstrdup(name)
                } else {
                    m_ref.filename = ptr::null_mut();
                    name
                };
                tv_list_append_allocated_string(self.oldfiles, saved);
            }
            if !self.marks {
                return;
            }
            let b = reovim_shada_find_buffer(&mut self.files, name);
            if b.is_null() {
                return;
            }
            let m = *m_ref;
            let fm = EditorMark {
                position: position(m.position),
                number: read(b, layout.number),
                timestamp: e.timestamp,
                view: empty_view(),
                additional: e.extra,
            };
            if is_local {
                if mark_set_local(m.name as i8, b, fm, !self.force) {
                    e.extra = ptr::null_mut();
                }
            } else {
                self.changed.insert(b as usize);
                let list = b.byte_add(layout.changes).cast::<EditorMark>();
                let count = read::<i32>(b, layout.change_count);
                let mut i = count;
                while i > 0 {
                    let old = *list.add(i as usize - 1);
                    if old.timestamp <= e.timestamp {
                        if reovim_shada_marks_equal(old.position, fm.position) {
                            i = -1;
                        }
                        break;
                    }
                    i -= 1;
                }
                if i > 0 && count == 100 {
                    free_fmark(*list);
                }
                let slice = core::slice::from_raw_parts_mut(list, 100);
                if let Some(pos) = marklist_insert_slot(slice, count as usize, i as isize) {
                    slice[pos] = fm;
                    write(b, layout.change_count, (count + 1).min(100));
                    e.extra = ptr::null_mut();
                }
            }
        }
    }
    unsafe fn consume(&mut self, mut e: Entry) {
        // SAFETY: Main-thread dispatch of a parsed ShaDa `Entry`.
        unsafe {
            match &mut e.data {
                EntryData::Empty => std::process::abort(),
                EntryData::Unknown { .. } | EntryData::Header(_) => {}
                EntryData::Search(_) => search(e, self.force),
                EntryData::Substitution(_) => replacement(e, self.force),
                EntryData::History(h) => {
                    if let Some(merger) = self.histories.get_mut(h.kind as usize) {
                        reovim_shada_hms_insert(merger, e, true);
                    }
                }
                EntryData::Register(_) => register(e, self.force),
                EntryData::Variable(v) => {
                    var_set_global(v.name, v.value);
                    v.value.kind = 0;
                }
                EntryData::GlobalMark(_) | EntryData::Jump(_) => {
                    global_mark(&mut self.files, e, self.force)
                }
                EntryData::Buffers(_) => buffers(e),
                EntryData::LocalMark(_) | EntryData::Change(_) => self.local_mark(e),
            }
        }
    }
    unsafe fn finish(&mut self, history: bool) {
        unsafe {
            if history {
                for (idx, h) in self.histories.iter_mut().enumerate() {
                    reovim_shada_hms_insert_whole_neovim_history(h);
                    clr_history(idx as i32);
                    let (mut at, mut count) = (ptr::null_mut(), ptr::null_mut());
                    let a = hist_get_array_raw(idx as u8, &raw mut at, &raw mut count)
                        .cast::<crate::value::abi_types::HistoryEntry>();
                    if !a.is_null() {
                        reovim_shada_hms_to_he_array(h, a, at, count);
                    }
                    reovim_shada_hms_dealloc(h);
                }
            }
            if !self.changed.is_empty() {
                walk_windows(|w| {
                    let h = retired::restore();
                    let b = read::<Native>(w, h.win_buf);
                    if self.changed.contains(&(b as usize)) {
                        write(w, h.change_index, read::<i32>(b, h.change_count));
                    }
                });
            }
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_read(fp: *mut File, flags: i32) {
    // SAFETY: Caller supplies a valid ShaDa reader `fp` on the main thread.
    unsafe {
        let h = retired::restore();
        let mut state = Restore {
            files: HashMap::new(),
            changed: HashSet::new(),
            names: HashSet::new(),
            oldfiles: get_vim_var_list(h.oldfiles),
            force: flags & 4 != 0,
            marks: flags & 2 != 0,
            get_old: false,
            histories: core::array::from_fn(|_| Merger::default()),
        };
        state.get_old = flags & (8 | 4) != 0
            && (state.force || state.oldfiles.is_null() || (*state.oldfiles).len == 0);
        let mut wanted = 0;
        if flags & 1 != 0 {
            wanted = (1 << 2) | (1 << 3) | (1 << 8) | (1 << 5) | (1 << 7);
            if *crate::startup::globals_retired::p_hi.get().cast::<i64>() != 0 {
                wanted |= 1 << 4
            }
            if !reovim_find_shada_parameter(i32::from(b'!')).is_null() {
                wanted |= 1 << 6
            }
            if !reovim_find_shada_parameter(i32::from(b'%')).is_null()
                && read::<i32>(
                    read::<Native>(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<Native>(),
                        h.args,
                    ),
                    h.argc,
                ) == 0
            {
                wanted |= 1 << 9
            }
        }
        if state.marks && reovim_get_shada_parameter(i32::from(b'\'')) > 0 {
            wanted |= (1 << 10) | (1 << 11)
        }
        if state.get_old {
            wanted |= 1 << 10
        }
        if wanted == 0 {
            return;
        }
        let history = wanted & (1 << 4) != 0;
        if history {
            // Each merger borrows entries until all disk records have been read.
            init_history();
            for (idx, h) in state.histories.iter_mut().enumerate() {
                reovim_shada_hms_init(
                    h,
                    idx as u8,
                    (*crate::startup::globals_retired::p_hi.get().cast::<i64>()) as usize,
                    true,
                    true,
                );
            }
        }
        if state.get_old && (state.oldfiles.is_null() || state.force) {
            state.oldfiles = reovim_tv_list_alloc(-1);
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_vim_var_list(
                h.oldfiles,
                state.oldfiles,
            );
        }
        loop {
            let mut e = Entry::empty();
            match reovim_shada_read_next_item(fp, &mut e, wanted, 0) {
                Status::Success => state.consume(e),
                Status::Malformed => continue,
                _ => break,
            }
        }
        state.finish(history);
    }
}
