//! Restore selected ShaDa records into live editor state with timestamp and ownership checks.
use super::{
    emit::{Replacement, walk_windows},
    history::*,
    parse::reovim_shada_read_next_item,
    snapshots::*,
    *,
};
use crate::upcalls_l5_edit::{
    reovim_upcall_l5e_m_free_fmark as free_fmark, reovim_upcall_l5e_m_free_xfmark as free_xfmark,
    reovim_upcall_l5e_m_set_global as mark_set_global,
    reovim_upcall_l5e_m_set_local as mark_set_local,
};
use crate::{
    garray::array_host,
    maps::{self, Map, Set},
    options::magic_isset,
    os_time::reovim_os_time as os_time,
    regex::direct::regtilde,
    upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch as set_no_hlsearch,
    upcalls_l5_input::{
        reovim_upcall_l5i_h_clr as clr_history,
        reovim_upcall_l5i_h_get_array as hist_get_array_raw,
        reovim_upcall_l5i_h_init as init_history, reovim_upcall_l5i_reg_op_get as op_reg_get_raw,
        reovim_upcall_l5i_reg_op_set as op_reg_set,
    },
    value::abi_types::YankRegister,
    value::{
        List,
        abi_types::{ExtendedMark, Mark as EditorMark, MarkView as View},
        expression::evaluator::{
            parser::direct::var_set_global, reovim_set_vim_var_list, vars::get_vim_var_list,
        },
        mbyte::Position,
        reovim_tv_list_alloc, tv_list_append_allocated_string,
        window::{frame::direct::buflist_setfpos, reovim_buflist_new},
    },
};
use core::mem;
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
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_sub_get_replacement as retired_sub_get_replacement,
    reovim_upcall_l4e_sub_set_replacement as retired_sub_set_replacement,
};
use crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;
use crate::value::typval_retired::reovim_value_host;
use crate::value::window::eval_retired::REOVIM_WINDOW_HOST;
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
unsafe fn search(e: &mut Entry, force: bool) {
    unsafe {
        let s = e.data.search;
        if !force {
            let mut current = MaybeUninit::uninit();
            if s.substitute {
                get_substitute_pattern(current.as_mut_ptr())
            } else {
                get_search_pattern(current.as_mut_ptr())
            };
            let pat = current.assume_init();
            if !pat.text.is_null() && pat.timestamp >= e.timestamp {
                reovim_shada_free_shada_entry(e);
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
unsafe fn replacement(e: &mut Entry, force: bool) {
    unsafe {
        if !force {
            let mut p = MaybeUninit::uninit();
            sub_get_replacement(p.as_mut_ptr());
            let p = p.assume_init();
            if !p.text.is_null() && p.timestamp >= e.timestamp {
                reovim_shada_free_shada_entry(e);
                return;
            }
        }
        let text = e.data.substitution;
        sub_set_replacement(Replacement {
            text,
            timestamp: e.timestamp,
            extra: e.extra,
        });
        regtilde(text, i32::from(magic_isset()), false);
    }
}
unsafe fn register(e: &mut Entry, force: bool) {
    unsafe {
        let r = e.data.reg;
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
        if !save {
            reovim_shada_free_shada_entry(e);
        }
    }
}
unsafe fn global_mark(cache: *mut Map, e: &mut Entry, force: bool) {
    unsafe {
        let layout = retired::restore();
        let buf = reovim_shada_find_buffer(cache, e.data.mark.filename);
        if !buf.is_null() {
            free(e.data.mark.filename);
            e.data.mark.filename = ptr::null_mut();
        }
        let m = e.data.mark;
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
        if e.kind == 7 {
            if !mark_set_global(m.name as i8, fm, !force) {
                reovim_shada_free_shada_entry(e);
            }
            return;
        }
        let list = (*(&raw mut crate::startup::globals_retired::curwin).cast::<Native>())
            .byte_add(layout.jumps)
            .cast::<ExtendedMark>();
        let count = read::<i32>(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<Native>(),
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
        i = reovim_shada_marklist_insert(list.cast(), size_of::<ExtendedMark>(), count, i);
        if i < 0 {
            reovim_shada_free_shada_entry(e);
            return;
        }
        list.add(i as usize).write(fm);
        let count = (count + 1).min(100);
        write(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<Native>(),
            layout.jump_count,
            count,
        );
        let idx = read::<i32>(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<Native>(),
            layout.jump_index,
        );
        if idx >= i && idx < count {
            write(
                *(&raw mut crate::startup::globals_retired::curwin).cast::<Native>(),
                layout.jump_index,
                idx + 1,
            );
        }
    }
}
unsafe fn buffers(e: &mut Entry) {
    unsafe {
        let layout = retired::restore();
        let v = e.data.buffers;
        for i in 0..v.count {
            let b = &mut *v.items.add(i);
            let short = path_try_shorten_fname(b.filename);
            let buf = reovim_buflist_new(b.filename, short, 0, 2, &raw const REOVIM_WINDOW_HOST);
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
                    *(&raw mut crate::startup::globals_retired::curwin).cast::<Native>(),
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
        reovim_shada_free_shada_entry(e);
    }
}
struct Restore {
    files: Map,
    changed: Set,
    names: Set,
    oldfiles: *mut List,
    get_old: bool,
    marks: bool,
    force: bool,
    histories: [Merger; 5],
}
impl Restore {
    unsafe fn local_mark(&mut self, e: &mut Entry) {
        unsafe {
            let layout = retired::restore();
            let name = e.data.mark.filename;
            if self.get_old
                && !maps::reovim_set_has(
                    &raw mut self.names,
                    (&raw const name).cast(),
                    size_of::<Native>(),
                    2,
                    array_host(),
                )
            {
                let saved = if self.marks {
                    xstrdup(name)
                } else {
                    e.data.mark.filename = ptr::null_mut();
                    name
                };
                maps::reovim_set_put(
                    &raw mut self.names,
                    (&raw const saved).cast(),
                    size_of::<Native>(),
                    2,
                    ptr::null_mut(),
                    array_host(),
                );
                tv_list_append_allocated_string(self.oldfiles, saved);
            }
            if !self.marks {
                reovim_shada_free_shada_entry(e);
                return;
            }
            let b = reovim_shada_find_buffer(&raw mut self.files, name);
            if b.is_null() {
                reovim_shada_free_shada_entry(e);
                return;
            }
            let m = e.data.mark;
            let fm = EditorMark {
                position: position(m.position),
                number: read(b, layout.number),
                timestamp: e.timestamp,
                view: empty_view(),
                additional: e.extra,
            };
            if e.kind == 10 {
                if !mark_set_local(m.name as i8, b, fm, !self.force) {
                    reovim_shada_free_shada_entry(e);
                    return;
                }
            } else {
                maps::reovim_set_put(
                    &raw mut self.changed,
                    (&raw const b).cast(),
                    size_of::<Native>(),
                    (size_of::<Native>() == 8) as u32,
                    ptr::null_mut(),
                    array_host(),
                );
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
                i = reovim_shada_marklist_insert(list.cast(), size_of::<EditorMark>(), count, i);
                if i >= 0 {
                    list.add(i as usize).write(fm);
                    write(b, layout.change_count, (count + 1).min(100));
                } else {
                    free(fm.additional);
                }
            }
            free(name);
        }
    }
    unsafe fn consume(&mut self, e: &mut Entry) {
        unsafe {
            match e.kind {
                0 => std::process::abort(),
                -1 => {}
                1 => reovim_shada_free_shada_entry(e),
                2 => search(e, self.force),
                3 => replacement(e, self.force),
                4 => {
                    if let Some(h) = self.histories.get_mut(e.data.history.kind as usize) {
                        reovim_shada_hms_insert(h, e, true);
                    } else {
                        reovim_shada_free_shada_entry(e);
                    }
                }
                5 => register(e, self.force),
                6 => {
                    var_set_global(e.data.variable.name, e.data.variable.value);
                    e.data.variable.value.kind = 0;
                    reovim_shada_free_shada_entry(e);
                }
                7 | 8 => global_mark(&raw mut self.files, e, self.force),
                9 => buffers(e),
                10 | 11 => self.local_mark(e),
                _ => std::process::abort(),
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
            if self.changed.hash.occupied != 0 {
                walk_windows(|w| {
                    let h = retired::restore();
                    let b = read::<Native>(w, h.win_buf);
                    if maps::reovim_set_has(
                        &raw mut self.changed,
                        (&raw const b).cast(),
                        size_of::<Native>(),
                        (size_of::<Native>() == 8) as u32,
                        array_host(),
                    ) {
                        write(w, h.change_index, read::<i32>(b, h.change_count));
                    }
                });
            }
            maps::reovim_set_destroy(&raw mut self.changed, array_host());
            for i in 0..self.files.set.hash.keys as usize {
                free(*self.files.set.keys.cast::<Native>().add(i));
            }
            maps::reovim_map_destroy(&raw mut self.files, array_host());
            maps::reovim_set_destroy(&raw mut self.names, array_host());
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_read(fp: *mut File, flags: i32) {
    unsafe {
        let h = retired::restore();
        let mut state: Restore = mem::zeroed();
        state.oldfiles = get_vim_var_list(h.oldfiles);
        state.force = flags & 4 != 0;
        state.marks = flags & 2 != 0;
        state.get_old = flags & (8 | 4) != 0
            && (state.force || state.oldfiles.is_null() || (*state.oldfiles).len == 0);
        let mut wanted = 0;
        if flags & 1 != 0 {
            wanted = (1 << 2) | (1 << 3) | (1 << 8) | (1 << 5) | (1 << 7);
            if *(&raw mut crate::startup::globals_retired::p_hi).cast::<i64>() != 0 {
                wanted |= 1 << 4
            }
            if !reovim_find_shada_parameter(i32::from(b'!')).is_null() {
                wanted |= 1 << 6
            }
            if !reovim_find_shada_parameter(i32::from(b'%')).is_null()
                && read::<i32>(
                    read::<Native>(
                        *(&raw mut crate::startup::globals_retired::curwin).cast::<Native>(),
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
                    (*(&raw mut crate::startup::globals_retired::p_hi).cast::<i64>()) as usize,
                    true,
                    true,
                );
            }
        }
        if state.get_old && (state.oldfiles.is_null() || state.force) {
            state.oldfiles = reovim_tv_list_alloc(&raw const reovim_value_host, -1);
            reovim_set_vim_var_list(&raw const reovim_evaluator_host, h.oldfiles, state.oldfiles);
        }
        loop {
            let mut e = MaybeUninit::uninit();
            match reovim_shada_read_next_item(fp, e.as_mut_ptr(), wanted, 0) {
                Status::Success => state.consume(&mut e.assume_init()),
                Status::Malformed => continue,
                _ => break,
            }
        }
        state.finish(history);
    }
}
