//! Restore selected ShaDa records into live editor state with timestamp and ownership checks.
use super::{history::*, parse::reovim_shada_read_next_item, snapshots::*, *};
use crate::{
    options::magic_isset,
    regex::{expand_tildes, has_previous_replacement},
    upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch as set_no_hlsearch,
    upcalls_l5_input::reovim_upcall_l5i_h_init as init_history,
    value::{
        List,
        abi_types::{Mark as EditorMark, MarkView as View},
        mbyte::Position,
        owned::OwnedList,
        window::{buflist_new, frame::direct::buflist_setfpos},
    },
};
use core::mem;
use reovim_base::buffer_marks::BufferMark;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::global_marks::{GlobalMark, GlobalMarkName};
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
use crate::paths::retired::offset_in_current_directory;
use crate::search::patterns::{Offset, Pattern, SharedText, state as search_state};
use reovim_base::jump_list::{FromShada, Jump};
use reovim_base::{
    registers::{self, Slot},
    yank_register::YankRegister,
};
use reovim_command::command::ex_cmds_retired::{
    LastReplacement, last_replacement, restore_replacement,
};
use reovim_edit::input::{history, register::op_reg_set};
use reovim_edit::value::marks::{mark_set_global, mark_set_local};
use reovim_expr::value::expression::evaluator::{parser::set_global, vars::share_vim_list};
use std::rc::Rc;
fn position([line, col, extra]: [i32; 3]) -> Position {
    Position { line, col, extra }
}
fn empty_view() -> View {
    View::NONE
}
fn search(e: Entry, force: bool) {
    let EntryData::Search(s) = e.data else {
        return;
    };
    if !force
        && !search_state::reovim_search_pattern_cleared(s.substitute)
        && search_state::reovim_search_pattern_timestamp(s.substitute) >= e.timestamp
    {
        return;
    }
    let offset = Offset {
        dir: if s.backward { b'?' } else { b'/' },
        line: s.has_offset,
        end: s.at_end,
        amount: s.offset,
    };
    let pat = Pattern::restored(
        Some(SharedText::new(&s.pattern)),
        s.magic,
        !s.smartcase,
        e.timestamp,
        offset,
        e.extra,
    );
    search_state::remember_pattern(s.substitute, pat);
    if s.last {
        search_state::reovim_search_set_last_used(s.substitute);
        set_no_hlsearch(!s.highlight);
    }
}
fn replacement(e: Entry, force: bool) {
    let EntryData::Substitution(text) = e.data else {
        return;
    };
    if !force && last_replacement().is_some_and(|last| last.timestamp >= e.timestamp) {
        return;
    }
    // Without a text for `~` to stand for, the remembered text itself loses each `~`.
    let first = !has_previous_replacement();
    let text = match expand_tildes(&text, magic_isset(), false) {
        Some(expanded) if first => expanded.into(),
        _ => text,
    };
    restore_replacement(LastReplacement {
        text,
        timestamp: e.timestamp,
        extra: e.extra,
    });
}
fn register(mut e: Entry, force: bool) {
    let EntryData::Register(r) = &mut e.data else {
        return;
    };
    let Some(slot) = Slot::of_name(i32::from(r.name)) else {
        return;
    };
    if !matches!(r.kind, 0..=2) || !(force || registers::get(slot).timestamp < e.timestamp) {
        return;
    }
    let lines = r.lines.take_owned();
    let mut value = YankRegister::new(r.kind, r.width as i32, e.timestamp, lines);
    value.set_extra(e.extra);
    op_reg_set(r.name as i8, value, r.unnamed);
}
/// The number of the buffer that a file is in, or 0 and its name.
fn mark_file(files: &mut FileBuffers, filename: Rc<CStr>) -> (i32, Option<Rc<CStr>>) {
    match files.find(&filename) {
        Some(buffer) => (buffer.as_ref().number(), None),
        None => (0, Some(filename)),
    }
}
fn global_mark(files: &mut FileBuffers, e: Entry, force: bool) {
    let EntryData::GlobalMark(m) = e.data else {
        return;
    };
    let Some(global) = GlobalMarkName::new(m.name) else {
        return;
    };
    let (number, name) = mark_file(files, m.filename);
    let mark = GlobalMark {
        mark: EditorMark {
            position: position(m.position),
            number,
            timestamp: e.timestamp,
            view: empty_view(),
            additional: ptr::null_mut(),
        },
        name,
        extra: e.extra,
    };
    mark_set_global(global, mark, !force);
}
fn buffers(e: Entry) {
    let EntryData::Buffers(items) = e.data else {
        return;
    };
    for b in items {
        let short = offset_in_current_directory(&b.filename);
        let made = buflist_new(Some(&b.filename), Some(&b.filename[short..]), 0, 2);
        if let Some(mut live_buf) = made {
            let pos = position(b.pos);
            let mark = EditorMark {
                position: pos,
                number: 0,
                timestamp: now_timestamp(),
                view: empty_view(),
                additional: ptr::null_mut(),
            };
            live_buf.set_mark(BufferMark::LAST_CURSOR, mark);
            live_buf.set_listed_extra(b.extra);
            buflist_setfpos(
                Some(live_buf),
                crate::value::window::host::curwin_live_mut(),
                pos.line,
                pos.col,
                false,
            );
        }
    }
}
struct Restore {
    files: FileBuffers,
    changed: HashSet<BufferNumber>,
    names: HashSet<Box<[u8]>>,
    /// `v:oldfiles`.
    oldfiles: Option<OwnedList>,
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
    fn jump(&mut self, e: Entry) {
        let EntryData::Jump(m) = e.data else {
            return;
        };
        let (file, name) = mark_file(&mut self.files, m.filename);
        let name = name.map(|name| (*name).to_owned());
        let extra = e.extra;
        self.jumps.push(Jump {
            position: position(m.position),
            file,
            timestamp: e.timestamp,
            view: empty_view(),
            from_shada: (name.is_some() || extra.is_some())
                .then(|| Box::new(FromShada { name, extra })),
        });
    }
    fn local_mark(&mut self, e: Entry) {
        let is_local = matches!(e.data, EntryData::LocalMark(_));
        let (EntryData::LocalMark(m) | EntryData::Change(m)) = e.data else {
            return;
        };
        if self.get_old
            && self.names.insert(m.filename.to_bytes().into())
            && let Some(oldfiles) = &mut self.oldfiles
        {
            oldfiles.append_text(Some(&m.filename));
        }
        if !self.marks {
            return;
        }
        let Some(mut live_b) = self.files.find(&m.filename) else {
            return;
        };
        let fm = EditorMark {
            position: position(m.position),
            number: live_b.read(buf::NUMBER),
            timestamp: e.timestamp,
            view: empty_view(),
            additional: ptr::null_mut(),
        };
        if is_local {
            mark_set_local(m.name, &mut live_b, fm, e.extra, !self.force);
        } else {
            self.changed.insert(BufferNumber::of(live_b.as_ref()));
            live_b.merge_change(fm, e.extra);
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
                set_global(&v.name, &mut v.value);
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
                history::replace(idx, merged_lines(h));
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
    let (mut state, wanted, history) = {
        let oldfiles = share_vim_list(h.oldfiles);
        let mut state = Restore {
            files: FileBuffers::default(),
            changed: HashSet::new(),
            names: HashSet::new(),
            oldfiles,
            force: flags & 4 != 0,
            marks: flags & 2 != 0,
            get_old: false,
            histories: core::array::from_fn(|_| Merger::default()),
            jumps: Vec::new(),
        };
        state.get_old = flags & (8 | 4) != 0
            && (state.force || state.oldfiles.as_ref().is_none_or(|files| files.is_empty()));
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
                .is_some_and(|window| window.arg_count() == 0);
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
        if state.get_old && (state.oldfiles.is_none() || state.force) {
            let files = OwnedList::new();
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_vim_var(
                h.oldfiles,
                files.clone().into(),
            );
            state.oldfiles = Some(files);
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
