//! The emulator behind one `:terminal` and the host that receives its callbacks.
//!
//! Callbacks run while the emulator is borrowed mutably, so none of them runs editor code. What
//! has to run some (the channel writer behind `output`, watchers of `b:term_title`) is kept as an
//! [`Effect`], and [`with`] carries it out when the borrow has ended. [`input`] stops at the end of
//! each sequence that left an effect. Editor code thus finds the emulator free: it can write to
//! it, resize it and read its cells, as a callback of nvim can.
//!
//! Destroying the terminal only ends its name; the caller of [`with`] still holds the state.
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
use core::cell::RefCell;

/// Size of the OSC 52 decode buffer.
const SELECTION_BUFLEN: usize = 1024;

pub(super) struct Emulator {
    vt: RefCell<Vterm>,
}

/// What a callback leaves for the time after the borrow of the emulator: it can run editor code.
enum Effect {
    /// Bytes for the job.
    Output(Vec<u8>),
    Title(Vec<u8>),
}

/// Receives the emulator's callbacks for `term`.
pub(super) struct TermCallbacks<'a> {
    term: &'a TermData,
    /// URI an OSC 8 sequence set, applied to the pen by the state.
    uri: Option<i32>,
    effects: Vec<Effect>,
}

impl Emulator {
    /// An emulator that [`setup`] has still to prepare.
    pub(super) fn new(rows: i32, cols: i32) -> Self {
        let mut state = State::new(rows, cols);
        state.set_utf8(true);
        state.set_selection_callbacks(SELECTION_BUFLEN);
        Self {
            vt: RefCell::new(Vterm::with_state(state)),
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

/// Runs `f` on the emulator of `term` with its host, then what the callbacks left to do. `None`
/// if a callback of the emulator asks.
pub(super) fn with<R>(
    term: &TermData,
    f: impl FnOnce(&mut Vterm, &mut TermCallbacks<'_>) -> R,
) -> Option<R> {
    let mut host = TermCallbacks {
        term,
        uri: None,
        effects: Vec::new(),
    };
    let r = f(&mut *term.emulator.vt.try_borrow_mut().ok()?, &mut host);
    for effect in host.effects {
        match effect {
            Effect::Output(bytes) => reovim_terminal_send(term, &bytes),
            Effect::Title(title) => requests::set_title(term, &title),
        }
    }
    Some(r)
}

/// Reads the emulator of `term`. `None` if a callback of the emulator asks.
pub(super) fn get<R>(term: &TermData, f: impl FnOnce(&Vterm) -> R) -> Option<R> {
    Some(f(&*term.emulator.vt.try_borrow().ok()?))
}

/// `vterm_input_write`.
pub(super) fn input(term: &TermData, mut bytes: &[u8]) {
    while let Some(Some(consumed)) = with(term, |vt, host| vt.input_write(bytes, host)) {
        with(term, |vt, _| vt.state.end_sequence());
        bytes = &bytes[consumed..];
    }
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
        if let (Prop::Title, PropValue::Str(frag)) = (prop, val) {
            let title = requests::collect_title(self.term, frag);
            self.effects.extend(title.map(Effect::Title));
            return true;
        }
        requests::reovim_term_settermprop(prop as i32, val.int(), self.term) != 0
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
        self.effects.push(Effect::Output(bytes.to_vec()));
    }
    fn pause(&self) -> bool {
        !self.effects.is_empty()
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
