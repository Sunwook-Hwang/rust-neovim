//! Restore selected ShaDa records into live editor state with timestamp and ownership checks.
use super::{
    emit::Replacement,
    history::*,
    pack::{additional_parts, api_bytes},
    parse::reovim_shada_read_next_item,
    snapshots::*,
    *,
};
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_free_fmark as free_fmark;
use crate::{
    options::magic_isset,
    regex::{expand_tildes, has_previous_replacement},
    upcalls_l4_eval::{
        reovim_upcall_l4e_set_no_hlsearch as set_no_hlsearch,
        reovim_upcall_l4e_v_get_list as get_vim_var_list,
    },
    upcalls_l5_input::reovim_upcall_l5i_h_init as init_history,
    value::{
        List,
        abi_types::{ExtendedMark, Mark as EditorMark, MarkView as View},
        mbyte::Position,
        reovim_tv_list_alloc, tv_list_append_allocated_string,
        window::{frame::direct::buflist_setfpos, reovim_buflist_new},
    },
};
use core::mem;
use reovim_base::buffer_marks::BufferMark;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::change_list::ExtraFields;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow, alist, buf, win};
use std::collections::HashSet;
#[repr(C)]
pub(super) struct Layout {
    pub(super) args: usize,
    pub(super) argc: usize,
    pub(super) number: usize,
    pub(super) win_buf: usize,
    pub(super) change_index: usize,
    pub(super) oldfiles: i32,
}
use crate::paths::retired::entry_path_try_shorten_fname as path_try_shorten_fname;
use crate::search::patterns::{ExtraKeys, Offset, Pattern, SharedText, state as search_state};
use crate::upcalls_l4_eval::reovim_upcall_l4e_sub_set_replacement as retired_sub_set_replacement;
use reovim_base::jump_list::{FromShada, Jump};
use reovim_base::{
    registers::{self, Slot},
    yank_register::{RegisterLine, YankRegister},
};
use reovim_edit::input::{
    register::op_reg_set, reovim_clr_history as clr_history,
    reovim_hist_get_array as hist_get_array_raw,
};
use reovim_edit::value::marks::direct::mark_set_global;
use reovim_edit::value::marks::mark_set_local;
use reovim_expr::value::expression::evaluator::parser::direct::var_set_global;
use std::ffi::CString;
fn position([line, col, extra]: [i32; 3]) -> Position {
    Position { line, col, extra }
}
fn empty_view() -> View {
    View::NONE
}
fn search(mut e: Entry, force: bool) {
    let EntryData::Search(s) = e.data else {
        return;
    };
    if !force
        && !search_state::reovim_search_pattern_cleared(s.substitute)
        && search_state::reovim_search_pattern_timestamp(s.substitute) >= e.timestamp
    {
        return;
    }
    // SAFETY: The entry owns a text of `size` bytes, freed with it after it was copied, and its
    // extra keys, which are taken out of it.
    let (text, extra) = unsafe {
        (
            (!s.pattern.data.is_null()).then(|| SharedText::new(api_bytes(s.pattern))),
            ExtraKeys::from_owned(mem::replace(&mut e.extra, ptr::null_mut()).cast()),
        )
    };
    let offset = Offset {
        dir: if s.backward { b'?' } else { b'/' },
        line: s.has_offset,
        end: s.at_end,
        amount: s.offset,
    };
    let pat = Pattern::restored(text, s.magic, !s.smartcase, e.timestamp, offset, extra);
    search_state::remember_pattern(s.substitute, pat);
    if s.last {
        search_state::reovim_search_set_last_used(s.substitute);
        set_no_hlsearch(!s.highlight);
    }
}
fn replacement(mut e: Entry, force: bool) {
    // SAFETY: Main-thread substitute replacement restore; transfers ownership of `text` and `extra` when applied.
    unsafe {
        let EntryData::Substitution(text) = e.data else {
            return;
        };
        if !force {
            let p = Replacement::current();
            if !p.text.is_null() && p.timestamp >= e.timestamp {
                return;
            }
        }
        let extra = e.extra;
        e.disarm();
        // Without a text for `~` to stand for, the remembered text itself loses each `~`.
        let first = !has_previous_replacement();
        let text = match expand_tildes(CStr::from_ptr(text.cast()), magic_isset(), false) {
            Some(expanded) if first => {
                xfree(text.cast());
                xstrdup(expanded.as_ptr().cast()).cast()
            }
            _ => text,
        };
        retired_sub_set_replacement(mem::transmute::<
            Replacement,
            crate::value::abi_types::Replacement,
        >(Replacement {
            text,
            timestamp: e.timestamp,
            extra,
        }));
    }
}
fn register(mut e: Entry, force: bool) {
    let EntryData::Register(r) = e.data else {
        return;
    };
    let Some(slot) = Slot::of_name(i32::from(r.name)) else {
        return;
    };
    if !matches!(r.kind, 0..=2) || !(force || registers::get(slot).timestamp < e.timestamp) {
        return;
    }
    // SAFETY: The entry owns `count` texts of `size` bytes and a NUL, their array and its extra keys.
    // They move into the register, and `disarm` keeps the entry from freeing them.
    let value = unsafe {
        let lines = if r.contents.is_null() {
            Vec::new()
        } else {
            core::slice::from_raw_parts(r.contents, r.count)
                .iter()
                .map(|line| RegisterLine::from_raw(line.data, line.size))
                .collect()
        };
        let mut value = YankRegister::new(r.kind, r.width as i32, e.timestamp, lines);
        value.set_additional(e.extra);
        e.disarm();
        xfree(r.contents.cast());
        value
    };
    op_reg_set(r.name as i8, value, r.unnamed);
}
/// The number of the buffer `mark` is in, or 0 and the name of its file. The name is dropped when
/// there is a buffer.
fn mark_file<'m>(files: &mut FileBuffers, mark: &'m mut Mark) -> (i32, Option<&'m CStr>) {
    // SAFETY: The entry of `mark` owns its NUL-terminated file name; a buffer that is found is live.
    unsafe {
        let name = CStr::from_ptr(mark.filename.cast());
        let Some(buf) = files.find(name) else {
            return (0, Some(name));
        };
        xfree(mark.filename.cast());
        mark.filename = ptr::null_mut();
        (buf.as_ref().read(buf::NUMBER), None)
    }
}
fn global_mark(files: &mut FileBuffers, mut e: Entry, force: bool) {
    let EntryData::GlobalMark(m) = &mut e.data else {
        return;
    };
    let fm = ExtendedMark {
        mark: EditorMark {
            position: position(m.position),
            number: mark_file(files, m).0,
            timestamp: e.timestamp,
            view: empty_view(),
            additional: e.extra,
        },
        name: m.filename,
    };
    // The mark table takes the name and the extra keys when it takes the mark.
    if mark_set_global(m.name as i8, fm, !force) {
        e.disarm();
    }
}
/// What a jump keeps of its ShaDa entry, if anything.
fn from_shada(name: Option<CString>, fields: Native) -> Option<Box<FromShada>> {
    let (count, packed) = additional_parts(fields);
    let extra = ExtraFields::new(count, packed);
    (name.is_some() || extra.is_some()).then(|| Box::new(FromShada { name, extra }))
}
fn buffers(mut e: Entry) {
    // SAFETY: Main-thread buffer list restore; transfers `b.extra` to created buffers and drops the rest.
    unsafe {
        let EntryData::Buffers(items) = &mut e.data else {
            return;
        };
        for b in items.iter_mut() {
            let short = path_try_shorten_fname(b.filename);
            let buf = reovim_buflist_new(b.filename, short, 0, 2);
            if let Some(mut live_buf) = LiveBufferMut::from_raw(buf) {
                let pos = position(b.pos);
                let mark = EditorMark {
                    position: pos,
                    number: 0,
                    timestamp: now_timestamp(),
                    view: empty_view(),
                    additional: ptr::null_mut(),
                };
                live_buf.set_mark(BufferMark::LAST_CURSOR, mark);
                let curwin = crate::value::window::host::curwin_live()
                    .map_or(ptr::null_mut(), |w| w.as_ptr());
                buflist_setfpos(buf, curwin, pos.line, pos.col, false);
                let offset = retired::snapshots().additional;
                xfree(read::<Native>(buf, offset));
                write(buf, offset, b.extra);
                b.extra = ptr::null_mut();
            }
        }
    }
}
struct Restore {
    files: FileBuffers,
    changed: HashSet<BufferNumber>,
    names: HashSet<Box<[u8]>>,
    oldfiles: *mut List,
    get_old: bool,
    marks: bool,
    force: bool,
    histories: [Merger; 5],
    /// Jumps read but not yet in the list of the window.
    jumps: Vec<Jump>,
}
impl Restore {
    /// Gives the jumps read so far to the current window. Due before anything that can run a script,
    /// which may look at them or go to another window.
    fn add_jumps(&mut self) {
        if !self.jumps.is_empty()
            && let Some(window) = crate::value::window::host::curwin_id()
        {
            window.with_jumps(|list| {
                self.jumps
                    .drain(..)
                    .for_each(|jump| list.insert_by_time(jump))
            });
        }
    }
    fn jump(&mut self, mut e: Entry) {
        let EntryData::Jump(m) = &mut e.data else {
            return;
        };
        let position = position(m.position);
        let (file, name) = mark_file(&mut self.files, m);
        self.jumps.push(Jump {
            position,
            file,
            timestamp: e.timestamp,
            view: empty_view(),
            from_shada: from_shada(name.map(Into::into), e.extra),
        });
    }
    fn local_mark(&mut self, mut e: Entry) {
        // SAFETY: Caller supplies a valid local-mark or change entry on the main thread.
        unsafe {
            let is_local = matches!(e.data, EntryData::LocalMark(_));
            let (EntryData::LocalMark(m_ref) | EntryData::Change(m_ref)) = &mut e.data else {
                return;
            };
            let name = m_ref.filename;
            let name_cstr = CStr::from_ptr(name.cast());
            let name_bytes = name_cstr.to_bytes();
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
            let Some(mut live_b) = self.files.find(name_cstr) else {
                return;
            };
            let m = *m_ref;
            let fm = EditorMark {
                position: position(m.position),
                number: live_b.read(buf::NUMBER),
                timestamp: e.timestamp,
                view: empty_view(),
                additional: ptr::null_mut(),
            };
            let (count, packed) = additional_parts(e.extra);
            let extra = ExtraFields::new(count, packed);
            if is_local {
                mark_set_local(m.name, &mut live_b, fm, extra, !self.force);
            } else {
                self.changed.insert(BufferNumber::of(live_b.as_ref()));
                live_b.merge_change(fm, extra);
            }
        }
    }
    fn consume(&mut self, mut e: Entry) {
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
                self.add_jumps();
                // SAFETY: Main-thread global variable assignment from a decoded ShaDa `Variable`.
                unsafe {
                    var_set_global(v.name, v.value);
                }
                v.value.kind = 0;
            }
            EntryData::GlobalMark(_) => global_mark(&mut self.files, e, self.force),
            EntryData::Jump(_) => self.jump(e),
            EntryData::Buffers(_) => {
                self.add_jumps();
                buffers(e)
            }
            EntryData::LocalMark(_) | EntryData::Change(_) => self.local_mark(e),
        }
    }
    fn finish(&mut self, history: bool) {
        self.add_jumps();
        if history {
            for (idx, h) in self.histories.iter_mut().enumerate() {
                reovim_shada_hms_insert_whole_neovim_history(h);
                // SAFETY: Main-thread history table reset and repopulation from `Merger`.
                unsafe {
                    clr_history(idx as i32);
                    let (mut at, mut count) = (ptr::null_mut(), ptr::null_mut());
                    let a = hist_get_array_raw(idx as u8, &raw mut at, &raw mut count)
                        .cast::<crate::value::abi_types::HistoryEntry>();
                    if !a.is_null() {
                        let slice = core::slice::from_raw_parts_mut(a, h.list.limit);
                        let (new_idx, new_count) = reovim_shada_hms_to_he_array(h, slice);
                        *at = new_idx;
                        *count = new_count;
                    }
                }
                reovim_shada_hms_dealloc(h);
            }
        }
        if !self.changed.is_empty() {
            reovim_base::live_state::for_each_window_mut(|w| {
                if let Some(b) = w.as_ref().buffer()
                    && self.changed.contains(&BufferNumber::of(b))
                {
                    w.write(win::CHANGELIST_INDEX, b.change_count());
                }
            });
        }
    }
}
pub(super) fn reovim_shada_read(fp: &mut File, flags: i32) {
    let h = retired::restore();
    // SAFETY: Main-thread read of editor globals (`oldfiles`, `p_hi`, `curwin` arglist) and history init.
    let (mut state, wanted, history) = unsafe {
        let mut state = Restore {
            files: FileBuffers::default(),
            changed: HashSet::new(),
            names: HashSet::new(),
            oldfiles: get_vim_var_list(h.oldfiles),
            force: flags & 4 != 0,
            marks: flags & 2 != 0,
            get_old: false,
            histories: core::array::from_fn(|_| Merger::default()),
            jumps: Vec::new(),
        };
        state.get_old = flags & (8 | 4) != 0
            && (state.force || state.oldfiles.is_null() || (*state.oldfiles).is_empty());
        let mut wanted = 0;
        let p_hi = p_hi_limit();
        if flags & 1 != 0 {
            wanted = (1 << 2) | (1 << 3) | (1 << 8) | (1 << 5) | (1 << 7);
            if p_hi != 0 {
                wanted |= 1 << 4
            }
            if has_shada_parameter(b'!') {
                wanted |= 1 << 6
            }
            let empty_alist = crate::value::window::host::curwin_live()
                .and_then(LiveWindow::alist)
                .is_some_and(|a| a.read(alist::COUNT) == 0);
            if has_shada_parameter(b'%') && empty_alist {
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
            let p_hi = p_hi as usize;
            for (idx, merger) in state.histories.iter_mut().enumerate() {
                reovim_shada_hms_init(merger, idx as u8, p_hi, true, true);
            }
        }
        if state.get_old && (state.oldfiles.is_null() || state.force) {
            state.oldfiles = reovim_tv_list_alloc(-1);
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_vim_var_list(
                h.oldfiles,
                state.oldfiles,
            );
        }
        (state, wanted, history)
    };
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
