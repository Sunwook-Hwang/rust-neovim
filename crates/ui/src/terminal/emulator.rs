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
    Terminal, cells, refresh, reovim_term_theme, reovim_terminal_send, requests, retired,
    vterm::{
        parser::{StringFragment, Terminator},
        screen::{DamageSize, ScreenCallbacks, ScreenCell, Vterm},
        state::{Pos, Prop, PropValue, Rect, State},
    },
};
use crate::value::mbyte::retired::utf_ptr2cells_len;
use core::{
    cell::{Cell, RefCell},
    mem, ptr,
};
use std::{collections::HashMap, rc::Rc};

/// Size of the OSC 52 decode buffer.
const SELECTION_BUFLEN: usize = 1024;

pub(super) struct Emulator {
    vt: RefCell<Vterm>,
    /// The emulator is borrowed by [`with`].
    busy: Cell<bool>,
    /// Input received while busy.
    deferred: RefCell<Vec<u8>>,
    /// [`free`] was called while busy: drop when the current call ends.
    release: Cell<bool>,
}

thread_local! {
    static EMULATORS: RefCell<HashMap<usize, Rc<Emulator>>> = RefCell::new(HashMap::new());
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
    let slot = Rc::new(Emulator {
        vt: RefCell::new(vt),
        busy: Cell::new(false),
        deferred: RefCell::new(Vec::new()),
        release: Cell::new(false),
    });
    EMULATORS.with(|m| {
        m.borrow_mut().insert(term as usize, slot);
    });
    ptr::null_mut()
}

/// Frees the emulator of `term`.
pub(super) unsafe fn free(term: Terminal) {
    let key = term as usize;
    let should_remove = EMULATORS.with(|m| {
        m.borrow()
            .get(&key)
            .is_some_and(|slot| slot.should_drop_on_release())
    });
    if should_remove {
        EMULATORS.with(|m| {
            m.borrow_mut().remove(&key);
        });
    }
}

impl Emulator {
    /// Returns `true` when the emulator can be dropped immediately; while `busy`,
    /// records a deferred release and returns `false`.
    fn should_drop_on_release(&self) -> bool {
        if self.busy.get() {
            self.release.set(true);
            false
        } else {
            true
        }
    }
}

struct BusyGuard {
    key: usize,
    slot: Rc<Emulator>,
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.slot.busy.set(false);
        if self.slot.release.get() {
            EMULATORS.with(|m| {
                let mut map = m.borrow_mut();
                if map
                    .get(&self.key)
                    .is_some_and(|cur| Rc::ptr_eq(cur, &self.slot))
                {
                    map.remove(&self.key);
                }
            });
        }
    }
}

/// Runs `f` on the emulator of `term` with its host, then any input that
/// arrived meanwhile. `None` if the emulator is already in use.
pub(super) unsafe fn with<R>(
    term: Terminal,
    f: impl FnOnce(&mut Vterm, &mut TermCallbacks) -> R,
) -> Option<R> {
    let key = term as usize;
    let slot = EMULATORS.with(|m| m.borrow().get(&key).cloned())?;
    if slot.busy.get() {
        return None;
    }
    slot.busy.set(true);
    let _guard = BusyGuard {
        key,
        slot: Rc::clone(&slot),
    };
    let mut vt = slot.vt.borrow_mut();
    let mut host = TermCallbacks::new(term);
    let r = f(&mut vt, &mut host);
    if !slot.deferred.borrow().is_empty() {
        loop {
            let mut bytes = mem::take(&mut *slot.deferred.borrow_mut());
            if bytes.is_empty() {
                break;
            }
            vt.input_write(&bytes, &mut host);
            let mut def = slot.deferred.borrow_mut();
            if def.is_empty() {
                bytes.clear();
                *def = bytes;
                break;
            }
        }
        // The queued input skipped the flush its own receive would do.
        vt.screen.flush_damage(&mut host);
    }
    Some(r)
}

/// Reads the emulator of `term`. `None` while it is in use.
pub(super) unsafe fn get<R>(term: Terminal, f: impl FnOnce(&Vterm) -> R) -> Option<R> {
    let slot = EMULATORS.with(|m| m.borrow().get(&(term as usize)).cloned())?;
    if slot.busy.get() {
        None
    } else {
        let vt = slot.vt.borrow();
        Some(f(&vt))
    }
}

/// True while the emulator of `term` is in use.
pub(super) unsafe fn busy(term: Terminal) -> bool {
    EMULATORS.with(|m| {
        m.borrow()
            .get(&(term as usize))
            .is_some_and(|slot| slot.busy.get())
    })
}

/// `vterm_input_write`. Input that arrives while the emulator is in use runs
/// after the current write; returns false in that case.
pub(super) unsafe fn input(term: Terminal, bytes: &[u8]) -> bool {
    let Some(slot) = EMULATORS.with(|m| m.borrow().get(&(term as usize)).cloned()) else {
        return false;
    };
    if slot.busy.get() {
        slot.deferred.borrow_mut().extend_from_slice(bytes);
        return false;
    }
    // SAFETY: Caller passes a live `Terminal` handle; `slot` is idle and owned on this thread.
    unsafe { with(term, |vt, host| vt.input_write(bytes, host)).is_some() }
}

/// `vterm_get_size`: (rows, cols).
pub(super) unsafe fn size(term: Terminal) -> Option<(i32, i32)> {
    // SAFETY: Caller passes a live `Terminal` handle owned on this thread.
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
        // SAFETY: `self.term` is a live `Terminal` handle for the duration of `Vterm::input_write`.
        unsafe {
            refresh::reovim_terminal_invalidate_terminal(self.term, rect.start_row, rect.end_row)
        }
    }
    fn moverect(&mut self, dest: Rect, src: Rect) -> bool {
        // SAFETY: `self.term` is a live `Terminal` handle for the duration of the callback.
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
        // SAFETY: `self.term` is a live `Terminal` handle for the duration of the callback.
        unsafe { refresh::reovim_term_movecursor(self.term, pos.row, pos.col) }
    }
    fn settermprop(&mut self, prop: Prop, val: &PropValue<'_>) -> bool {
        let (value, p, len, first, last) = match *val {
            PropValue::Str(f) if prop == Prop::Title => {
                (0, f.bytes.as_ptr(), f.bytes.len(), f.initial, f.final_)
            }
            _ => (val.int(), ptr::null(), 0, false, false),
        };
        // SAFETY: `p` is null or points to `f.bytes` (`len` bytes) valid for this synchronous call,
        // and `self.term` is a live `Terminal` handle.
        unsafe {
            requests::reovim_term_settermprop(prop as i32, value, p, len, first, last, self.term)
                != 0
        }
    }
    fn bell(&mut self) {
        crate::ui::vim_beep(retired::transport().bell);
    }
    fn theme(&mut self) -> Option<bool> {
        let mut dark = false;
        // SAFETY: `&raw mut dark` is valid writable storage and `self.term` is a live `Terminal`.
        unsafe {
            reovim_term_theme(&raw mut dark, self.term);
        }
        Some(dark)
    }
    fn sb_pushline(&mut self, cells: &[ScreenCell]) {
        // SAFETY: `cells` is a valid slice and `self.term` is a live `Terminal` handle.
        unsafe {
            cells::reovim_term_sb_push(cells, self.term);
        }
    }
    fn sb_popline(&mut self, cells: &mut [ScreenCell]) -> bool {
        // SAFETY: `cells` is a valid mutable slice and `self.term` is a live `Terminal` handle.
        unsafe { cells::reovim_term_sb_pop(cells, self.term) }
    }
    fn sb_clear(&mut self) -> bool {
        // SAFETY: `self.term` is a live `Terminal` handle.
        unsafe {
            cells::reovim_term_sb_clear(self.term);
        }
        true
    }
    fn fallback_osc(&mut self, command: i32, frag: StringFragment<'_>) -> bool {
        // SAFETY: `frag.bytes` is a valid slice, `&mut self.uri` is exclusive, and `self.term` is live.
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
        // SAFETY: `command` and `frag.bytes` are valid slices and `self.term` is a live `Terminal`.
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
        // SAFETY: `frag.bytes` is a valid slice and `self.term` is a live `Terminal`.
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
        // SAFETY: `frag.bytes` is valid for `frag.bytes.len()` bytes and `self.term` is live.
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
        // SAFETY: `bytes` is valid for `bytes.len()` bytes and `self.term` is a live `Terminal`.
        unsafe { reovim_terminal_send(self.term, bytes.as_ptr(), bytes.len()) }
    }
    fn take_pen_uri(&mut self) -> Option<i32> {
        self.uri.take()
    }
    fn is_composing(&mut self, prev: u32, c: u32, state: &mut i32) -> bool {
        crate::grapheme::composes_with(
            prev as i32,
            c as i32,
            state,
            crate::value::mbyte::arabic_shaping(),
            |c1, c2, st| crate::utf8proc::grapheme_break_stateful(c1, c2, Some(st)),
        )
    }
    fn cells(&mut self, grapheme: &[u8]) -> i32 {
        // SAFETY: `grapheme` is a valid UTF-8 slice readable for `grapheme.len()` bytes.
        unsafe { utf_ptr2cells_len(grapheme.as_ptr(), grapheme.len() as i32) }
    }
    fn schar_from_buf(&mut self, grapheme: &[u8]) -> u32 {
        crate::grid::controller::schar_from_slice(grapheme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_while_busy_is_deferred() {
        let e = Emulator {
            vt: RefCell::new(Vterm::with_state(State::new(2, 4))),
            busy: Cell::new(true),
            deferred: RefCell::new(Vec::new()),
            release: Cell::new(false),
        };
        assert!(!e.should_drop_on_release());
        assert!(e.release.get(), "a busy emulator must stay alive");
        e.busy.set(false);
        assert!(e.should_drop_on_release());
    }
}
