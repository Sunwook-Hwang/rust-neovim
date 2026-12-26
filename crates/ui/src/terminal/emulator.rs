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
//! - Destroying the terminal only ends its name; the caller of [`with`] still holds the state.
use super::{
    cells,
    record::TermData,
    refresh, reovim_terminal_send, requests,
    vterm::{
        parser::{StringFragment, Terminator},
        screen::{DamageSize, ScreenCallbacks, ScreenCell, Vterm},
        state::{Pos, Prop, PropValue, Rect, State},
    },
};
use core::{
    cell::{Cell, RefCell},
    mem,
};

/// Size of the OSC 52 decode buffer.
const SELECTION_BUFLEN: usize = 1024;

pub(super) struct Emulator {
    vt: RefCell<Vterm>,
    /// The emulator is borrowed by [`with`].
    busy: Cell<bool>,
    /// Input received while busy.
    deferred: RefCell<Vec<u8>>,
}

/// Receives the emulator's callbacks for `term`.
pub(super) struct TermCallbacks<'a> {
    term: &'a TermData,
    /// URI an OSC 8 sequence set, applied to the pen by the state.
    uri: Option<i32>,
}

impl Emulator {
    /// An emulator that [`setup`] has still to prepare.
    pub(super) fn new(rows: i32, cols: i32) -> Self {
        let mut state = State::new(rows, cols);
        state.set_utf8(true);
        state.set_selection_callbacks(SELECTION_BUFLEN);
        Self {
            vt: RefCell::new(Vterm::with_state(state)),
            busy: Cell::new(false),
            deferred: RefCell::new(Vec::new()),
        }
    }
}

/// Sets the emulator of a new terminal up as `terminal_alloc` does.
pub(super) fn setup(term: &TermData) {
    with(term, |vt, host| {
        vt.screen.enable_altscreen(true);
        vt.screen.enable_reflow(true);
        vt.screen.set_damage_merge(host, DamageSize::Scroll);
        vt.screen_reset(true, host);
    });
}

struct BusyGuard<'a>(&'a Cell<bool>);

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// Runs `f` on the emulator of `term` with its host, then any input that
/// arrived meanwhile. `None` if the emulator is already in use.
pub(super) fn with<R>(
    term: &TermData,
    f: impl FnOnce(&mut Vterm, &mut TermCallbacks<'_>) -> R,
) -> Option<R> {
    let slot = &term.emulator;
    if slot.busy.replace(true) {
        return None;
    }
    let _guard = BusyGuard(&slot.busy);
    let mut vt = slot.vt.borrow_mut();
    let mut host = TermCallbacks { term, uri: None };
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
pub(super) fn get<R>(term: &TermData, f: impl FnOnce(&Vterm) -> R) -> Option<R> {
    let slot = &term.emulator;
    (!slot.busy.get()).then(|| f(&slot.vt.borrow()))
}

/// True while the emulator of `term` is in use.
pub(super) fn busy(term: &TermData) -> bool {
    term.emulator.busy.get()
}

/// `vterm_input_write`. Input that arrives while the emulator is in use runs
/// after the current write; returns false in that case.
pub(super) fn input(term: &TermData, bytes: &[u8]) -> bool {
    if busy(term) {
        term.emulator.deferred.borrow_mut().extend_from_slice(bytes);
        return false;
    }
    with(term, |vt, host| vt.input_write(bytes, host)).is_some()
}

/// `vterm_get_size`: (rows, cols).
pub(super) fn size(term: &TermData) -> Option<(i32, i32)> {
    get(term, |vt| (vt.state.rows, vt.state.cols))
}

fn terminator(t: Terminator) -> i32 {
    match t {
        Terminator::Bel => 0,
        Terminator::St => 1,
    }
}

impl ScreenCallbacks for TermCallbacks<'_> {
    fn damage(&mut self, rect: Rect) {
        refresh::reovim_terminal_invalidate_terminal(self.term, rect.start_row, rect.end_row);
    }
    fn moverect(&mut self, dest: Rect, src: Rect) -> bool {
        self.damage(Rect {
            start_row: dest.start_row.min(src.start_row),
            end_row: dest.end_row.max(src.end_row),
            ..dest
        });
        true
    }
    fn movecursor(&mut self, pos: Pos, _oldpos: Pos, _visible: bool) {
        refresh::reovim_term_movecursor(self.term, pos.row, pos.col);
    }
    fn settermprop(&mut self, prop: Prop, val: &PropValue<'_>) -> bool {
        let (value, bytes, first, last) = match *val {
            PropValue::Str(f) if prop == Prop::Title => (0, f.bytes, f.initial, f.final_),
            _ => (val.int(), &[][..], false, false),
        };
        requests::reovim_term_settermprop(prop as i32, value, bytes, first, last, self.term) != 0
    }
    fn bell(&mut self) {
        crate::ui::vim_beep(super::retired::K_OPT_BO_FLAG_TERM);
    }
    fn theme(&mut self) -> Option<bool> {
        Some(reovim_base::option_values::BACKGROUND.first_byte() == b'd')
    }
    fn sb_pushline(&mut self, cells: &[ScreenCell]) {
        cells::reovim_term_sb_push(cells, self.term);
    }
    fn sb_popline(&mut self, cells: &mut [ScreenCell]) -> bool {
        cells::reovim_term_sb_pop(cells, self.term)
    }
    fn sb_clear(&mut self) -> bool {
        cells::reovim_term_sb_clear(self.term);
        true
    }
    fn fallback_osc(&mut self, command: i32, frag: StringFragment<'_>) -> bool {
        requests::collect(
            requests::Request::Osc(command),
            self.term,
            frag.bytes,
            frag.initial,
            frag.final_,
            terminator(frag.terminator),
            &mut self.uri,
        ) != 0
    }
    fn fallback_dcs(&mut self, command: &[u8], frag: StringFragment<'_>) -> bool {
        requests::collect(
            requests::Request::Dcs(command),
            self.term,
            frag.bytes,
            frag.initial,
            frag.final_,
            terminator(frag.terminator),
            &mut None,
        ) != 0
    }
    fn fallback_apc(&mut self, frag: StringFragment<'_>) -> bool {
        requests::collect(
            requests::Request::Apc,
            self.term,
            frag.bytes,
            frag.initial,
            frag.final_,
            terminator(frag.terminator),
            &mut None,
        ) != 0
    }
    fn selection_set(&mut self, mask: u16, frag: StringFragment<'_>) {
        requests::reovim_term_selection_set(
            i32::from(mask),
            frag.bytes,
            frag.initial,
            frag.final_,
            self.term,
        );
    }
    fn output(&mut self, bytes: &[u8]) {
        reovim_terminal_send(self.term, bytes)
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
        if grapheme.first().is_none_or(|&b| b < 0x80) {
            return 1;
        }
        crate::value::mbyte::with_width_table(|table| {
            crate::unicode::bounded_cells_slice(
                grapheme,
                table,
                crate::utf8proc::unicode_property_bits,
            )
        })
    }
    fn schar_from_buf(&mut self, grapheme: &[u8]) -> u32 {
        crate::grid::controller::schar_from_slice(grapheme)
    }
}
