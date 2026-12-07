//! The emulator behind one `:terminal` and the host that receives its callbacks.
//!
//! Callbacks run while [`Vterm::input_write`] holds the emulator mutably, and
//! some of them run arbitrary editor code (buffer-variable watchers on the
//! title, the channel writer behind `output`). That code can reach the
//! terminal again. While the emulator is in use:
//!
//! - Input ([`input`]) is queued and written right after the current call,
//!   followed by one damage flush. A nested receive therefore skips its own
//!   synchronized-output check; the outer receive still makes it.
//! - Every other access is skipped, because [`with`] and [`get`] return `None`:
//!   keys, mouse events, paste brackets, focus reports and palette updates are
//!   dropped; the size check on resize and cell fetches are skipped (a fetch
//!   reports failure); a refresh reschedules itself.
//! - Freeing the emulator ([`free`]) is deferred until the current call ends.
use super::{
    Terminal, cells, refresh, reovim_term_bell, reovim_term_theme, reovim_terminal_send, requests,
    retired,
    vterm::{
        parser::{StringFragment, Terminator},
        screen::{DamageSize, ScreenCallbacks, ScreenCell, Vterm},
        state::{Pos, Prop, PropValue, Rect, State},
    },
};
use crate::{
    event::loop_state::read,
    grid::retired::entry_schar_from_buf,
    value::mbyte::retired::{utf_iscomposing, utf_ptr2cells_len},
};
use core::{mem, ptr};

/// Size of the OSC 52 decode buffer.
const SELECTION_BUFLEN: usize = 1024;

pub(super) struct Emulator {
    vt: Vterm,
    /// The emulator is borrowed by [`with`].
    busy: bool,
    /// Input received while busy.
    deferred: Vec<u8>,
    /// [`free`] was called while busy: drop when the current call ends.
    release: bool,
}

/// Receives the emulator's callbacks for the terminal at `term`.
pub(super) struct TermCallbacks {
    term: Terminal,
    /// URI an OSC 8 sequence set, applied to the pen by the state.
    uri: Option<i32>,
}

impl TermCallbacks {
    fn new(term: Terminal) -> Self {
        Self { term, uri: None }
    }
}

unsafe fn emulator(term: Terminal) -> *mut Emulator {
    unsafe { read(term, retired::transport().vt) }
}

/// Creates the emulator of `term`, set up as `terminal_alloc` does.
pub(super) unsafe fn new(term: Terminal, rows: i32, cols: i32) -> *mut Emulator {
    let mut state = State::new(rows, cols);
    state.set_utf8(true);
    state.set_selection_callbacks(SELECTION_BUFLEN);
    let mut vt = Vterm::with_state(state);
    let mut host = TermCallbacks::new(term);
    vt.screen.enable_altscreen(true);
    vt.screen.enable_reflow(true);
    vt.screen.set_damage_merge(&mut host, DamageSize::Scroll);
    vt.screen_reset(true, &mut host);
    Box::into_raw(Box::new(Emulator {
        vt,
        busy: false,
        deferred: Vec::new(),
        release: false,
    }))
}

/// Frees the emulator of `term`.
pub(super) unsafe fn free(term: Terminal) {
    unsafe {
        let e = emulator(term);
        if !e.is_null() {
            release(e);
        }
    }
}

impl Emulator {
    /// Returns `true` when the emulator can be dropped immediately; while `busy`,
    /// records a deferred release and returns `false`.
    fn should_drop_on_release(&mut self) -> bool {
        if self.busy {
            self.release = true;
            false
        } else {
            true
        }
    }
}

/// Drops the emulator at `e`, or, while it is in use, marks it to be dropped
/// when the current call ends.
unsafe fn release(e: *mut Emulator) {
    unsafe {
        if (*e).should_drop_on_release() {
            drop(Box::from_raw(e));
        }
    }
}

/// Runs `f` on the emulator of `term` with its host, then any input that
/// arrived meanwhile. `None` if the emulator is already in use.
pub(super) unsafe fn with<R>(
    term: Terminal,
    f: impl FnOnce(&mut Vterm, &mut TermCallbacks) -> R,
) -> Option<R> {
    unsafe {
        let e = emulator(term);
        if (*e).busy {
            return None;
        }
        (*e).busy = true;
        // Only the `vt` field is borrowed; re-entrant calls touch `busy` and
        // `deferred` through the raw pointer.
        let vt = &mut (*e).vt;
        let mut host = TermCallbacks::new(term);
        let r = f(vt, &mut host);
        if !(*e).deferred.is_empty() {
            while !(*e).deferred.is_empty() {
                let mut bytes = mem::take(&mut (*e).deferred);
                vt.input_write(&bytes, &mut host);
                if (*e).deferred.is_empty() {
                    bytes.clear();
                    (*e).deferred = bytes;
                }
            }
            // The queued input skipped the flush its own receive would do.
            vt.screen.flush_damage(&mut host);
        }
        (*e).busy = false;
        if (*e).release {
            drop(Box::from_raw(e));
        }
        Some(r)
    }
}

/// Reads the emulator of `term`. `None` while it is in use.
pub(super) unsafe fn get<R>(term: Terminal, f: impl FnOnce(&Vterm) -> R) -> Option<R> {
    unsafe {
        let e = emulator(term);
        if (*e).busy { None } else { Some(f(&(*e).vt)) }
    }
}

/// True while the emulator of `term` is in use.
pub(super) unsafe fn busy(term: Terminal) -> bool {
    unsafe { (*emulator(term)).busy }
}

/// `vterm_input_write`. Input that arrives while the emulator is in use runs
/// after the current write; returns false in that case.
pub(super) unsafe fn input(term: Terminal, bytes: &[u8]) -> bool {
    unsafe {
        let e = emulator(term);
        if (*e).busy {
            (*e).deferred.extend_from_slice(bytes);
            return false;
        }
        with(term, |vt, host| vt.input_write(bytes, host)).is_some()
    }
}

/// `vterm_get_size`: (rows, cols).
pub(super) unsafe fn size(term: Terminal) -> Option<(i32, i32)> {
    unsafe { get(term, |vt| (vt.state.rows, vt.state.cols)) }
}

fn terminator(t: Terminator) -> i32 {
    match t {
        Terminator::Bel => 0,
        Terminator::St => 1,
    }
}

impl ScreenCallbacks for TermCallbacks {
    fn damage(&mut self, rect: Rect) {
        unsafe {
            refresh::reovim_terminal_invalidate_terminal(self.term, rect.start_row, rect.end_row)
        }
    }
    fn moverect(&mut self, dest: Rect, src: Rect) -> bool {
        unsafe {
            refresh::reovim_terminal_invalidate_terminal(
                self.term,
                dest.start_row.min(src.start_row),
                dest.end_row.max(src.end_row),
            );
        }
        true
    }
    fn movecursor(&mut self, pos: Pos, _oldpos: Pos, _visible: bool) {
        unsafe { refresh::reovim_term_movecursor(self.term, pos.row, pos.col) }
    }
    fn settermprop(&mut self, prop: Prop, val: &PropValue<'_>) -> bool {
        let (value, p, len, first, last) = match *val {
            PropValue::Str(f) if prop == Prop::Title => {
                (0, f.bytes.as_ptr(), f.bytes.len(), f.initial, f.final_)
            }
            _ => (val.int(), ptr::null(), 0, false, false),
        };
        unsafe {
            requests::reovim_term_settermprop(prop as i32, value, p, len, first, last, self.term)
                != 0
        }
    }
    fn bell(&mut self) {
        unsafe {
            reovim_term_bell(self.term);
        }
    }
    fn theme(&mut self) -> Option<bool> {
        let mut dark = false;
        unsafe {
            reovim_term_theme(&raw mut dark, self.term);
        }
        Some(dark)
    }
    fn sb_pushline(&mut self, cells: &[ScreenCell]) {
        unsafe {
            cells::reovim_term_sb_push(cells, self.term);
        }
    }
    fn sb_popline(&mut self, cells: &mut [ScreenCell]) -> bool {
        unsafe { cells::reovim_term_sb_pop(cells, self.term) }
    }
    fn sb_clear(&mut self) -> bool {
        unsafe {
            cells::reovim_term_sb_clear(self.term);
        }
        true
    }
    fn fallback_osc(&mut self, command: i32, frag: StringFragment<'_>) -> bool {
        unsafe {
            requests::reovim_terminal_on_osc(
                command,
                frag.bytes,
                frag.initial,
                frag.final_,
                terminator(frag.terminator),
                self.term,
                &mut self.uri,
            ) != 0
        }
    }
    fn fallback_dcs(&mut self, command: &[u8], frag: StringFragment<'_>) -> bool {
        unsafe {
            requests::reovim_terminal_on_dcs(
                command,
                frag.bytes,
                frag.initial,
                frag.final_,
                terminator(frag.terminator),
                self.term,
            ) != 0
        }
    }
    fn fallback_apc(&mut self, frag: StringFragment<'_>) -> bool {
        unsafe {
            requests::reovim_terminal_on_apc(
                frag.bytes,
                frag.initial,
                frag.final_,
                terminator(frag.terminator),
                self.term,
            ) != 0
        }
    }
    fn selection_set(&mut self, mask: u16, frag: StringFragment<'_>) {
        unsafe {
            requests::reovim_term_selection_set(
                i32::from(mask),
                frag.bytes.as_ptr(),
                frag.bytes.len(),
                frag.initial,
                frag.final_,
                self.term,
            );
        }
    }
    fn output(&mut self, bytes: &[u8]) {
        unsafe { reovim_terminal_send(self.term, bytes.as_ptr(), bytes.len()) }
    }
    fn take_pen_uri(&mut self) -> Option<i32> {
        self.uri.take()
    }
    fn is_composing(&mut self, prev: u32, c: u32, state: &mut i32) -> bool {
        unsafe { utf_iscomposing(prev as i32, c as i32, state) }
    }
    fn cells(&mut self, grapheme: &[u8]) -> i32 {
        unsafe { utf_ptr2cells_len(grapheme.as_ptr(), grapheme.len() as i32) }
    }
    fn schar_from_buf(&mut self, grapheme: &[u8]) -> u32 {
        unsafe { entry_schar_from_buf(grapheme.as_ptr(), grapheme.len()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_while_busy_is_deferred() {
        let mut e = Emulator {
            vt: Vterm::with_state(State::new(2, 4)),
            busy: true,
            deferred: Vec::new(),
            release: false,
        };
        assert!(!e.should_drop_on_release());
        assert!(e.release, "a busy emulator must stay alive");
        e.busy = false;
        assert!(e.should_drop_on_release());
    }
}
