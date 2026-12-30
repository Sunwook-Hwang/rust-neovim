//! Screen layer (`screen.c`): a grid of cells kept up to date from the state
//! layer's callbacks, plus damage tracking, scrollback push/pop and reflow on
//! resize.
//!
//! A cell stores the glyph as an nvim `schar_T`. Graphemes of up to 4 bytes
//! are packed in place; longer ones go through the host's glyph cache
//! ([`ScreenCallbacks::schar_from_buf`]).

use super::parser::StringFragment;
use super::pen::{Attr, Color, Value};
use super::state::{
    BUFIDX_ALTSCREEN, BUFIDX_PRIMARY, GlyphInfo, LineInfo, Pos, Prop, PropValue, Rect, ScrollParts,
    State, StateCallbacks, StateFields, scroll_parts,
};

/// `schar_T` of the right half of a double-width glyph.
const SCHAR_GAP: u32 = u32::MAX;

/// One packed pen field: (shift, width in bits).
#[derive(Clone, Copy, Debug)]
pub struct Field(u8, u8);

pub const BOLD: Field = Field(0, 1);
pub const UNDERLINE: Field = Field(1, 2);
pub const ITALIC: Field = Field(3, 1);
pub const BLINK: Field = Field(4, 1);
pub const REVERSE: Field = Field(5, 1);
pub const CONCEAL: Field = Field(6, 1);
pub const STRIKE: Field = Field(7, 1);
pub const FONT: Field = Field(8, 4);
pub const SMALL: Field = Field(12, 1);
pub const BASELINE: Field = Field(13, 2);
pub const DIM: Field = Field(15, 1);
pub const OVERLINE: Field = Field(16, 1);
pub const DWL: Field = Field(17, 1);
pub const DHL: Field = Field(18, 2);
const PROTECTED: Field = Field(20, 1);

/// The C bitfields of `ScreenPen` / `VTermScreenCellAttrs`, packed in one word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attrs(u32);

impl Attrs {
    #[inline]
    pub fn get(self, f: Field) -> u8 {
        ((self.0 >> f.0) & ((1 << f.1) - 1)) as u8
    }

    /// Stores the low bits of `v`, like a C bitfield assignment.
    #[inline]
    pub fn set(&mut self, f: Field, v: u32) {
        let mask = ((1u32 << f.1) - 1) << f.0;
        self.0 = (self.0 & !mask) | ((v << f.0) & mask);
    }

    /// The bits a `VTermScreenCell` exports (all but the protected flag).
    fn exported(self) -> Self {
        let mut a = self;
        a.set(PROTECTED, 0);
        a
    }
}

/// `ScreenPen`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenPen {
    pub fg: Color,
    pub bg: Color,
    pub uri: i32,
    pub attrs: Attrs,
}

/// `ScreenCell`: the internal cell, 20 bytes like the C one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cell {
    pub schar: u32,
    pub pen: ScreenPen,
}

/// `VTermScreenCell`: a cell as the host sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScreenCell {
    pub schar: u32,
    pub width: i8,
    pub attrs: Attrs,
    pub fg: Color,
    pub bg: Color,
    pub uri: i32,
}

/// `VTermDamageSize`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub enum DamageSize {
    #[default]
    Cell,
    Row,
    Screen,
    Scroll,
}

impl DamageSize {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Row,
            2 => Self::Screen,
            3 => Self::Scroll,
            _ => Self::Cell,
        }
    }
}

/// `vterm_color_is_equal`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn color_is_equal(a: &Color, b: &Color) -> bool {
    if a.type_ != b.type_ {
        return false;
    }
    if a.is_indexed() {
        a.red == b.red
    } else {
        a.red == b.red && a.green == b.green && a.blue == b.blue
    }
}

/// Packs a grapheme of up to 4 bytes into an `schar_T` (`schar_from_buf`).
#[inline]
fn schar_pack(g: &[u8]) -> u32 {
    let mut b = [0u8; 4];
    b[..g.len()].copy_from_slice(g);
    u32::from_ne_bytes(b)
}

/// Receivers for screen changes (`VTermScreenCallbacks`), plus what the state
/// layer needs from the host. The host is assumed to set the damage,
/// moverect, scrollback push and pop callbacks, as nvim does.
pub trait ScreenCallbacks {
    fn damage(&mut self, _rect: Rect) {}
    /// Returning false makes the screen report the destination as damage.
    fn moverect(&mut self, _dest: Rect, _src: Rect) -> bool {
        false
    }
    fn movecursor(&mut self, _pos: Pos, _oldpos: Pos, _visible: bool) {}
    /// Returning false rejects the value.
    fn settermprop(&mut self, _prop: Prop, _val: &PropValue<'_>) -> bool {
        true
    }
    fn bell(&mut self) {}
    fn resize(&mut self, _rows: i32, _cols: i32) {}
    /// `Some(dark)` to answer a theme query. The default is the C screen
    /// without a theme callback: it answers "light".
    fn theme(&mut self) -> Option<bool> {
        Some(false)
    }
    fn sb_pushline(&mut self, _cells: &[ScreenCell]) {}
    /// Fills `cells` with the newest scrollback line; false if there is none.
    fn sb_popline(&mut self, _cells: &mut [ScreenCell]) -> bool {
        false
    }
    fn sb_clear(&mut self) -> bool {
        false
    }

    fn fallback_control(&mut self, _control: u8) -> bool {
        false
    }
    fn fallback_csi(
        &mut self,
        _leader: &[u8],
        _args: &[i64],
        _intermed: &[u8],
        _command: u8,
    ) -> bool {
        false
    }
    fn fallback_osc(&mut self, _command: i32, _frag: StringFragment<'_>) -> bool {
        false
    }
    fn fallback_dcs(&mut self, _command: &[u8], _frag: StringFragment<'_>) -> bool {
        false
    }
    fn fallback_apc(&mut self, _frag: StringFragment<'_>) -> bool {
        false
    }
    fn fallback_pm(&mut self, _frag: StringFragment<'_>) -> bool {
        false
    }
    fn fallback_sos(&mut self, _frag: StringFragment<'_>) -> bool {
        false
    }
    fn selection_set(&mut self, _mask: u16, _frag: StringFragment<'_>) {}
    fn selection_query(&mut self, _mask: u16) {}
    fn output(&mut self, _bytes: &[u8]) {}
    /// See [`StateCallbacks::pause`].
    fn pause(&self) -> bool {
        false
    }
    /// See [`StateCallbacks::take_pen_uri`].
    fn take_pen_uri(&mut self) -> Option<i32> {
        None
    }

    /// `utf_iscomposing`.
    fn is_composing(&mut self, prev: u32, c: u32, state: &mut i32) -> bool;
    /// `utf_ptr2cells_len`.
    fn cells(&mut self, grapheme: &[u8]) -> i32;
    /// `schar_from_buf` for a grapheme longer than 4 bytes.
    fn schar_from_buf(&mut self, grapheme: &[u8]) -> u32;
}

/// `VTermScreen`.
pub struct Screen {
    pub rows: i32,
    pub cols: i32,
    damage_merge: DamageSize,
    /// `start_row == -1` when nothing is stored.
    damaged: Rect,
    pending_scrollrect: Rect,
    pending_scroll_downward: i32,
    pending_scroll_rightward: i32,
    global_reverse: bool,
    reflow: bool,
    primary: Vec<Cell>,
    alt: Option<Vec<Cell>>,
    /// The alternate buffer is the one in use.
    on_alt: bool,
    sb_buffer: Vec<ScreenCell>,
    pen: ScreenPen,
}

const NO_RECT: Rect = Rect {
    start_row: -1,
    end_row: 0,
    start_col: 0,
    end_col: 0,
};

fn usize_of(v: i32) -> usize {
    usize::try_from(v).unwrap_or(0)
}

impl Screen {
    /// `screen_new`.
    pub fn new(rows: i32, cols: i32) -> Self {
        Self {
            rows,
            cols,
            damage_merge: DamageSize::Cell,
            damaged: NO_RECT,
            pending_scrollrect: NO_RECT,
            pending_scroll_downward: 0,
            pending_scroll_rightward: 0,
            global_reverse: false,
            reflow: false,
            primary: vec![Cell::default(); usize_of(rows) * usize_of(cols)],
            alt: None,
            on_alt: false,
            sb_buffer: vec![ScreenCell::default(); usize_of(cols)],
            pen: ScreenPen::default(),
        }
    }

    #[inline]
    fn buffer(&self) -> &[Cell] {
        match &self.alt {
            Some(alt) if self.on_alt => alt,
            _ => &self.primary,
        }
    }

    #[inline]
    fn buffer_mut(&mut self) -> &mut [Cell] {
        match &mut self.alt {
            Some(alt) if self.on_alt => alt,
            _ => &mut self.primary,
        }
    }

    /// Index of a cell of the buffer in use (`getcell`).
    #[inline]
    fn index(&self, row: i32, col: i32) -> Option<usize> {
        if row < 0 || row >= self.rows || col < 0 || col >= self.cols {
            return None;
        }
        Some(usize_of(row) * usize_of(self.cols) + usize_of(col))
    }

    /// The internal cell at `row`, `col` of the buffer in use.
    pub fn cell_at(&self, row: i32, col: i32) -> Option<&Cell> {
        self.index(row, col).map(|i| &self.buffer()[i])
    }

    /// Contiguous slice of internal cells for `row` of the active buffer.
    #[inline]
    pub fn row_cells(&self, row: i32) -> Option<&[Cell]> {
        if row < 0 || row >= self.rows {
            return None;
        }
        let cols = usize_of(self.cols);
        let start = usize_of(row) * cols;
        self.buffer().get(start..start + cols)
    }

    /// Exports cell pen attributes (stripping `PROTECTED` and applying `global_reverse`),
    /// matching [`Screen::get_cell`].
    #[inline]
    pub fn export_attrs(&self, attrs: Attrs) -> Attrs {
        let mut out = attrs.exported();
        out.set(
            REVERSE,
            u32::from(attrs.get(REVERSE)) ^ u32::from(self.global_reverse),
        );
        out
    }

    /// Returns `(schar, width)` for `col` in a row slice from [`Screen::row_cells`].
    #[inline]
    pub fn row_char_at(cells: &[Cell], col: usize) -> (u32, usize) {
        let schar = if cells[col].schar == SCHAR_GAP {
            0
        } else {
            cells[col].schar
        };
        let width = if col + 1 < cells.len() && cells[col + 1].schar == SCHAR_GAP {
            2
        } else {
            1
        };
        (schar, width)
    }

    /// `vterm_screen_enable_altscreen`.
    pub fn enable_altscreen(&mut self, on: bool) {
        if self.alt.is_none() && on {
            let blank = Cell {
                schar: 0,
                pen: self.pen,
            };
            self.alt = Some(vec![blank; usize_of(self.rows) * usize_of(self.cols)]);
        }
    }

    /// `vterm_screen_enable_reflow`.
    pub fn enable_reflow(&mut self, on: bool) {
        self.reflow = on;
    }

    /// `vterm_screen_get_cell`.
    pub fn get_cell(&self, pos: Pos) -> Option<ScreenCell> {
        let c = self.cell_at(pos.row, pos.col)?;
        let mut attrs = c.pen.attrs.exported();
        attrs.set(
            REVERSE,
            u32::from(c.pen.attrs.get(REVERSE)) ^ u32::from(self.global_reverse),
        );
        Some(ScreenCell {
            schar: if c.schar == SCHAR_GAP { 0 } else { c.schar },
            width: self.width_at(pos),
            attrs,
            fg: c.pen.fg,
            bg: c.pen.bg,
            uri: c.pen.uri,
        })
    }

    /// The `schar` and `width` that [`Screen::get_cell`] reports, without
    /// exporting the pen.
    #[cfg(test)]
    pub fn char_at(&self, pos: Pos) -> Option<(u32, i8)> {
        let c = self.cell_at(pos.row, pos.col)?;
        let schar = if c.schar == SCHAR_GAP { 0 } else { c.schar };
        Some((schar, self.width_at(pos)))
    }

    /// 2 when the next cell continues a wide character, else 1.
    fn width_at(&self, pos: Pos) -> i8 {
        let wide = pos.col < self.cols - 1
            && self
                .cell_at(pos.row, pos.col + 1)
                .is_some_and(|n| n.schar == SCHAR_GAP);
        if wide { 2 } else { 1 }
    }

    // ---- damage ----------------------------------------------------------

    fn damagerect(&mut self, cb: &mut impl ScreenCallbacks, rect: Rect) {
        let emit = match self.damage_merge {
            DamageSize::Cell => rect,
            DamageSize::Row => {
                if rect.end_row > rect.start_row + 1 {
                    self.flush_damage(cb);
                    rect
                } else if self.damaged.start_row == -1 {
                    self.damaged = rect;
                    return;
                } else if rect.start_row == self.damaged.start_row {
                    if self.damaged.start_col > rect.start_col {
                        self.damaged.start_col = rect.start_col;
                    }
                    if self.damaged.end_col < rect.end_col {
                        self.damaged.end_col = rect.end_col;
                    }
                    return;
                } else {
                    std::mem::replace(&mut self.damaged, rect)
                }
            }
            DamageSize::Screen | DamageSize::Scroll => {
                if self.damaged.start_row == -1 {
                    self.damaged = rect;
                } else {
                    rect_expand(&mut self.damaged, &rect);
                }
                return;
            }
        };
        cb.damage(emit);
    }

    fn damagescreen(&mut self, cb: &mut impl ScreenCallbacks) {
        let rect = Rect {
            start_row: 0,
            end_row: self.rows,
            start_col: 0,
            end_col: self.cols,
        };
        self.damagerect(cb, rect);
    }

    /// `vterm_screen_flush_damage`.
    pub fn flush_damage(&mut self, cb: &mut impl ScreenCallbacks) {
        if self.pending_scrollrect.start_row != -1 {
            let rect = self.pending_scrollrect;
            let (down, right) = (self.pending_scroll_downward, self.pending_scroll_rightward);
            self.scroll_user(cb, rect, down, right);
            self.pending_scrollrect.start_row = -1;
        }
        if self.damaged.start_row != -1 {
            cb.damage(self.damaged);
            self.damaged.start_row = -1;
        }
    }

    /// `vterm_screen_set_damage_merge`.
    pub fn set_damage_merge(&mut self, cb: &mut impl ScreenCallbacks, size: DamageSize) {
        self.flush_damage(cb);
        self.damage_merge = size;
    }

    /// The part of `vterm_screen_reset` before the state reset.
    fn clear_damage(&mut self) {
        self.damaged.start_row = -1;
        self.pending_scrollrect.start_row = -1;
    }

    // ---- state callbacks -------------------------------------------------

    fn putglyph(
        &mut self,
        cb: &mut impl ScreenCallbacks,
        schar: u32,
        info: &GlyphInfo<'_>,
        pos: Pos,
    ) {
        let Some(i) = self.index(pos.row, pos.col) else {
            return;
        };
        let pen = self.pen;
        let width = info.width;
        let cols = usize_of(self.cols);
        let col = usize_of(pos.col);
        let buf = self.buffer_mut();
        let cell = &mut buf[i];
        cell.schar = schar;
        if schar != 0 {
            cell.pen = pen;
        }
        cell.pen
            .attrs
            .set(PROTECTED, u32::from(info.protected_cell));
        cell.pen.attrs.set(DWL, u32::from(info.dwl));
        cell.pen.attrs.set(DHL, u32::from(info.dhl));
        if width > 1 {
            let end = (i + usize_of(width)).min(i - col + cols);
            for c in &mut buf[i + 1..end] {
                c.schar = SCHAR_GAP;
            }
        }
        let rect = Rect {
            start_row: pos.row,
            end_row: pos.row + 1,
            start_col: pos.col,
            end_col: pos.col + width,
        };
        self.damagerect(cb, rect);
    }

    fn putascii_run(
        &mut self,
        cb: &mut impl ScreenCallbacks,
        bytes: &[u8],
        protected_cell: bool,
        dwl: bool,
        dhl: u8,
        pos: Pos,
    ) {
        if bytes.is_empty() {
            return;
        }
        let Some(start) = self.index(pos.row, pos.col) else {
            return;
        };
        let cols = usize_of(self.cols);
        let col = usize_of(pos.col);
        let count = bytes.len().min(cols.saturating_sub(col));
        if count == 0 {
            return;
        }
        let mut pen = self.pen;
        pen.attrs.set(PROTECTED, u32::from(protected_cell));
        pen.attrs.set(DWL, u32::from(dwl));
        pen.attrs.set(DHL, u32::from(dhl));
        let buf = self.buffer_mut();
        for (cell, &b) in buf[start..start + count].iter_mut().zip(&bytes[..count]) {
            cell.schar = u32::from_ne_bytes([b, 0, 0, 0]);
            cell.pen = pen;
        }
        if matches!(self.damage_merge, DamageSize::Cell) {
            for i in 0..count {
                let c = pos.col + i as i32;
                cb.damage(Rect {
                    start_row: pos.row,
                    end_row: pos.row + 1,
                    start_col: c,
                    end_col: c + 1,
                });
            }
        } else {
            self.damagerect(
                cb,
                Rect {
                    start_row: pos.row,
                    end_row: pos.row + 1,
                    start_col: pos.col,
                    end_col: pos.col + count as i32,
                },
            );
        }
    }

    fn sb_pushline_from_row(&mut self, cb: &mut impl ScreenCallbacks, row: i32) {
        let cols = usize_of(self.cols);
        for col in 0..self.cols {
            if let Some(c) = self.get_cell(Pos { row, col }) {
                self.sb_buffer[usize_of(col)] = c;
            }
        }
        cb.sb_pushline(&self.sb_buffer[..cols]);
    }

    fn moverect_internal(&mut self, cb: &mut impl ScreenCallbacks, dest: Rect, src: Rect) {
        if dest.start_row == 0 && dest.start_col == 0 && dest.end_col == self.cols && !self.on_alt {
            for row in 0..src.start_row {
                self.sb_pushline_from_row(cb, row);
            }
        }

        let cols = usize_of(src.end_col - src.start_col);
        let downward = src.start_row - dest.start_row;
        let (init_row, test_row, inc_row) = if downward < 0 {
            (dest.end_row - 1, dest.start_row - 1, -1)
        } else {
            (dest.start_row, dest.end_row, 1)
        };
        let mut row = init_row;
        while row != test_row {
            if let (Some(d), Some(s)) = (
                self.index(row, dest.start_col),
                self.index(row + downward, src.start_col),
            ) {
                self.buffer_mut().copy_within(s..s + cols, d);
            }
            row += inc_row;
        }
    }

    fn moverect_user(&mut self, cb: &mut impl ScreenCallbacks, dest: Rect, src: Rect) {
        if self.damage_merge != DamageSize::Scroll {
            self.flush_damage(cb);
        }
        if cb.moverect(dest, src) {
            return;
        }
        self.damagerect(cb, dest);
    }

    /// `erase_internal` for one row, whose line info is `info`.
    fn erase_row(
        &mut self,
        row: i32,
        start_col: i32,
        end_col: i32,
        selective: bool,
        info: LineInfo,
    ) {
        let blank = ScreenPen {
            fg: self.pen.fg,
            bg: self.pen.bg,
            ..ScreenPen::default()
        };
        let Some(first) = self.index(row, 0) else {
            return;
        };
        let lo = usize_of(start_col.clamp(0, self.cols));
        let hi = usize_of(end_col.clamp(0, self.cols));
        if lo >= hi {
            return;
        }
        for cell in &mut self.buffer_mut()[first + lo..first + hi] {
            if selective && cell.pen.attrs.get(PROTECTED) != 0 {
                continue;
            }
            cell.schar = 0;
            cell.pen = blank;
            cell.pen.attrs.set(DWL, u32::from(info.doublewidth));
            cell.pen.attrs.set(DHL, u32::from(info.doubleheight));
        }
    }

    fn erase_internal(&mut self, rect: Rect, selective: bool, lines: &[LineInfo]) {
        let mut row = rect.start_row.max(0);
        while row < rect.end_row {
            let Some(&info) = lines.get(usize_of(row)) else {
                break;
            };
            self.erase_row(row, rect.start_col, rect.end_col, selective, info);
            row += 1;
        }
    }

    /// `vterm_scroll_rect` with the internal move and erase.
    fn scroll_internal(
        &mut self,
        cb: &mut impl ScreenCallbacks,
        rect: Rect,
        downward: i32,
        rightward: i32,
        lines: &[LineInfo],
    ) {
        match scroll_parts(rect, downward, rightward) {
            ScrollParts::EraseAll(r) => self.erase_internal(r, false, lines),
            ScrollParts::Move { dest, src, erase } => {
                self.moverect_internal(cb, dest, src);
                self.erase_internal(erase, false, lines);
            }
        }
    }

    /// `vterm_scroll_rect` with the host move and damage.
    fn scroll_user(
        &mut self,
        cb: &mut impl ScreenCallbacks,
        rect: Rect,
        downward: i32,
        rightward: i32,
    ) {
        match scroll_parts(rect, downward, rightward) {
            ScrollParts::EraseAll(r) => self.damagerect(cb, r),
            ScrollParts::Move { dest, src, erase } => {
                self.moverect_user(cb, dest, src);
                self.damagerect(cb, erase);
            }
        }
    }

    fn scrollrect(
        &mut self,
        cb: &mut impl ScreenCallbacks,
        rect: Rect,
        downward: i32,
        rightward: i32,
        lines: &[LineInfo],
    ) {
        if self.damage_merge != DamageSize::Scroll {
            self.scroll_internal(cb, rect, downward, rightward, lines);
            self.flush_damage(cb);
            self.scroll_user(cb, rect, downward, rightward);
            return;
        }

        if self.damaged.start_row != -1 && !rect_intersects(&rect, &self.damaged) {
            self.flush_damage(cb);
        }

        if self.pending_scrollrect.start_row == -1 {
            self.pending_scrollrect = rect;
            self.pending_scroll_downward = downward;
            self.pending_scroll_rightward = rightward;
        } else if self.pending_scrollrect == rect
            && ((self.pending_scroll_downward == 0 && downward == 0)
                || (self.pending_scroll_rightward == 0 && rightward == 0))
        {
            self.pending_scroll_downward += downward;
            self.pending_scroll_rightward += rightward;
        } else {
            self.flush_damage(cb);
            self.pending_scrollrect = rect;
            self.pending_scroll_downward = downward;
            self.pending_scroll_rightward = rightward;
        }

        self.scroll_internal(cb, rect, downward, rightward, lines);

        if self.damaged.start_row == -1 {
            return;
        }

        let d = &mut self.damaged;
        if rect_contains(&rect, d) {
            // Scroll region entirely contains the damage; just move it
            d.start_row -= downward;
            d.end_row -= downward;
            d.start_col -= rightward;
            d.end_col -= rightward;
            rect_clip(d, &rect);
        } else if rect.start_col <= d.start_col && rect.end_col >= d.end_col && rightward == 0 {
            // A vertical scroll that cuts the damage region in half.
            if d.start_row >= rect.start_row && d.start_row < rect.end_row {
                d.start_row = (d.start_row - downward)
                    .max(rect.start_row)
                    .min(rect.end_row);
            }
            if d.end_row >= rect.start_row && d.end_row < rect.end_row {
                d.end_row = (d.end_row - downward).max(rect.start_row).min(rect.end_row);
            }
        }
    }

    fn setpenattr(&mut self, attr: Attr, val: &Value) {
        let (n, color) = match *val {
            Value::Bool(v) | Value::Int(v) => (v as u32, None),
            Value::Color(c) => (0, Some(c)),
        };
        let a = &mut self.pen.attrs;
        match attr {
            Attr::Bold => a.set(BOLD, n),
            Attr::Underline => a.set(UNDERLINE, n),
            Attr::Italic => a.set(ITALIC, n),
            Attr::Blink => a.set(BLINK, n),
            Attr::Reverse => a.set(REVERSE, n),
            Attr::Conceal => a.set(CONCEAL, n),
            Attr::Strike => a.set(STRIKE, n),
            Attr::Font => a.set(FONT, n),
            Attr::Small => a.set(SMALL, n),
            Attr::Baseline => a.set(BASELINE, n),
            Attr::Dim => a.set(DIM, n),
            Attr::Overline => a.set(OVERLINE, n),
            Attr::Uri => self.pen.uri = n as i32,
            Attr::Foreground => {
                if let Some(c) = color {
                    self.pen.fg = c;
                }
            }
            Attr::Background => {
                if let Some(c) = color {
                    self.pen.bg = c;
                }
            }
        }
    }

    fn settermprop(
        &mut self,
        cb: &mut impl ScreenCallbacks,
        prop: Prop,
        val: &PropValue<'_>,
    ) -> bool {
        match prop {
            Prop::AltScreen => {
                let on = val.int() != 0;
                if on && self.alt.is_none() {
                    return false;
                }
                self.on_alt = on;
                // Enabling erases the screen, which already reports damage.
                if !on {
                    self.damagescreen(cb);
                }
            }
            Prop::Reverse => {
                self.global_reverse = val.int() != 0;
                self.damagescreen(cb);
            }
            _ => {}
        }
        cb.settermprop(prop, val)
    }

    fn setlineinfo(
        &mut self,
        cb: &mut impl ScreenCallbacks,
        row: i32,
        new: &LineInfo,
        old: &LineInfo,
    ) {
        if new.doublewidth == old.doublewidth && new.doubleheight == old.doubleheight {
            return;
        }
        let cols = self.cols;
        let Some(first) = self.index(row, 0) else {
            return;
        };
        for cell in &mut self.buffer_mut()[first..first + usize_of(cols)] {
            cell.pen.attrs.set(DWL, u32::from(new.doublewidth));
            cell.pen.attrs.set(DHL, u32::from(new.doubleheight));
        }
        let rect = Rect {
            start_row: row,
            end_row: row + 1,
            start_col: 0,
            end_col: if new.doublewidth { cols / 2 } else { cols },
        };
        self.damagerect(cb, rect);
        if new.doublewidth {
            // The state has not stored the new line info yet.
            self.erase_row(row, cols / 2, cols, false, *old);
        }
    }

    // ---- resize ----------------------------------------------------------

    /// `resize_buffer`.
    #[allow(clippy::too_many_lines)]
    fn resize_buffer(
        &mut self,
        cb: &mut impl ScreenCallbacks,
        bufidx: usize,
        new_rows: i32,
        new_cols: i32,
        active: bool,
        fields: &mut StateFields,
    ) {
        let old_rows = self.rows;
        let old_cols = self.cols;
        let nc = usize_of(new_cols);
        let oc = usize_of(old_cols);

        let old_buffer = if bufidx == BUFIDX_PRIMARY {
            std::mem::take(&mut self.primary)
        } else {
            self.alt.take().unwrap_or_default()
        };
        let old_lineinfo = std::mem::take(&mut fields.lineinfos[bufidx]);
        let old_cont = |row: i32| {
            old_lineinfo
                .get(usize_of(row))
                .is_some_and(|li| li.continuation)
        };

        let mut new_buffer = vec![Cell::default(); usize_of(new_rows) * nc];
        let mut new_lineinfo = vec![LineInfo::default(); usize_of(new_rows)];
        let blank = Cell {
            schar: 0,
            pen: self.pen,
        };

        let mut old_row = old_rows - 1;
        let mut new_row = new_rows - 1;

        let old_cursor = fields.pos;
        let mut new_cursor = Pos { row: -1, col: -1 };

        // The final row known to be blank: spare space to scroll into.
        let mut final_blank_row = new_rows;

        let do_reflow = self.reflow && bufidx == BUFIDX_PRIMARY;

        while old_row >= 0 {
            let old_row_end = old_row;
            while do_reflow && old_row > 0 && old_cont(old_row) {
                old_row -= 1;
            }
            let old_row_start = old_row;

            let mut width = 0;
            for row in old_row_start..=old_row_end {
                if do_reflow && row < old_rows - 1 && old_cont(row + 1) {
                    width += old_cols;
                } else {
                    width += line_popcount(&old_buffer, row, old_cols);
                }
            }

            if final_blank_row == new_row + 1 && width == 0 {
                final_blank_row = new_row;
            }

            let new_height = if do_reflow && width != 0 {
                (width + new_cols - 1) / new_cols
            } else {
                1
            };

            let mut new_row_end = new_row;
            let mut new_row_start = new_row - new_height + 1;

            old_row = old_row_start;
            let mut old_col = 0;

            let spare_rows = new_rows - final_blank_row;

            if new_row_start < 0
                && spare_rows >= 0
                && (!active || new_cursor.row == -1 || (new_cursor.row - new_row_start) < new_rows)
            {
                // Scroll content down into the blank rows at the bottom.
                let downwards = (-new_row_start).min(spare_rows);
                let rowcount = usize_of(new_rows - downwards);
                let dw = usize_of(downwards);
                new_buffer.copy_within(0..rowcount * nc, dw * nc);
                new_lineinfo.copy_within(0..rowcount, dw);

                new_row += downwards;
                new_row_start += downwards;
                new_row_end += downwards;

                if new_cursor.row >= 0 {
                    new_cursor.row += downwards;
                }

                final_blank_row += downwards;
            }

            if new_row_start < 0 {
                if old_row_start <= old_cursor.row && old_cursor.row <= old_row_end {
                    new_cursor.row = 0;
                    new_cursor.col = old_cursor.col.min(new_cols - 1);
                }
                break;
            }

            new_row = new_row_start;
            old_row = old_row_start;
            while new_row <= new_row_end {
                let mut count = width.min(new_cols);
                width -= count;

                let mut new_col = 0;
                let nbase = usize_of(new_row) * nc;

                while count != 0 {
                    new_buffer[nbase + usize_of(new_col)] =
                        old_buffer[usize_of(old_row) * oc + usize_of(old_col)];

                    if old_cursor.row == old_row && old_cursor.col == old_col {
                        new_cursor = Pos {
                            row: new_row,
                            col: new_col,
                        };
                    }

                    old_col += 1;
                    if old_col == old_cols {
                        old_row += 1;
                        if !do_reflow {
                            new_col += 1;
                            break;
                        }
                        old_col = 0;
                    }

                    new_col += 1;
                    count -= 1;
                }

                if old_cursor.row == old_row && old_cursor.col >= old_col {
                    new_cursor = Pos {
                        row: new_row,
                        col: (old_cursor.col - old_col + new_col).min(new_cols - 1),
                    };
                }

                for c in &mut new_buffer[nbase + usize_of(new_col)..nbase + nc] {
                    *c = blank;
                }

                new_lineinfo[usize_of(new_row)].continuation = new_row > new_row_start;
                new_row += 1;
            }

            old_row = old_row_start - 1;
            new_row = new_row_start - 1;
        }

        if old_cursor.row <= old_row {
            // The cursor would have moved off the top; bring it within range.
            new_cursor = Pos {
                row: 0,
                col: old_cursor.col.min(new_cols - 1),
            };
        }

        if old_row >= 0 && bufidx == BUFIDX_PRIMARY {
            // Push spare lines to scrollback. The rows are read from the old
            // buffer, which is still the one `get_cell` sees.
            self.primary = old_buffer;
            for row in 0..=old_row {
                self.sb_pushline_from_row(cb, row);
            }
            if active {
                fields.pos.row -= old_row + 1;
            }
        }
        if new_row >= 0 && bufidx == BUFIDX_PRIMARY {
            // Backfill rows by popping scrollback.
            while new_row >= 0 {
                if !cb.sb_popline(&mut self.sb_buffer[..oc]) {
                    break;
                }
                let nbase = usize_of(new_row) * nc;
                let mut col = 0;
                while col < old_cols && col < new_cols {
                    let src = self.sb_buffer[usize_of(col)];
                    let dst = &mut new_buffer[nbase + usize_of(col)];
                    dst.schar = src.schar;
                    let mut attrs = src.attrs.exported();
                    attrs.set(DWL, u32::from(dst.pen.attrs.get(DWL)));
                    attrs.set(DHL, u32::from(dst.pen.attrs.get(DHL)));
                    attrs.set(PROTECTED, u32::from(dst.pen.attrs.get(PROTECTED)));
                    attrs.set(
                        REVERSE,
                        u32::from(src.attrs.get(REVERSE)) ^ u32::from(self.global_reverse),
                    );
                    dst.pen.attrs = attrs;
                    dst.pen.fg = src.fg;
                    dst.pen.bg = src.bg;
                    dst.pen.uri = src.uri;
                    if src.width == 2 && col < new_cols - 1 {
                        new_buffer[nbase + usize_of(col) + 1].schar = SCHAR_GAP;
                    }
                    col += i32::from(src.width).max(1);
                }
                while col < new_cols {
                    new_buffer[nbase + usize_of(col)] = blank;
                    col += 1;
                }
                new_row -= 1;
                if active {
                    fields.pos.row += 1;
                }
            }
        }
        if new_row >= 0 {
            // Scroll new rows back up to the top and blank the bottom.
            let moverows = usize_of(new_rows - new_row - 1);
            let from = usize_of(new_row + 1);
            new_buffer.copy_within(from * nc..(from + moverows) * nc, 0);
            new_lineinfo.copy_within(from..from + moverows, 0);

            new_cursor.row -= new_row + 1;

            for c in &mut new_buffer[moverows * nc..] {
                *c = blank;
            }
            for li in &mut new_lineinfo[moverows..] {
                *li = LineInfo::default();
            }
        }

        if bufidx == BUFIDX_PRIMARY {
            self.primary = new_buffer;
        } else {
            self.alt = Some(new_buffer);
        }
        fields.lineinfos[bufidx] = new_lineinfo;

        if active {
            fields.pos = new_cursor;
        }
    }

    fn resize(
        &mut self,
        cb: &mut impl ScreenCallbacks,
        new_rows: i32,
        new_cols: i32,
        fields: &mut StateFields,
    ) {
        let altscreen_active = self.alt.is_some() && self.on_alt;
        let old_rows = self.rows;
        let old_cols = self.cols;

        if new_cols > old_cols {
            // Large enough for a new or an old row.
            self.sb_buffer = vec![ScreenCell::default(); usize_of(new_cols)];
        }

        self.resize_buffer(
            cb,
            BUFIDX_PRIMARY,
            new_rows,
            new_cols,
            !altscreen_active,
            fields,
        );
        if self.alt.is_some() {
            self.resize_buffer(
                cb,
                BUFIDX_ALTSCREEN,
                new_rows,
                new_cols,
                altscreen_active,
                fields,
            );
        } else if new_rows != old_rows {
            fields.lineinfos[BUFIDX_ALTSCREEN] = vec![LineInfo::default(); usize_of(new_rows)];
        }

        self.rows = new_rows;
        self.cols = new_cols;

        if new_cols <= old_cols {
            self.sb_buffer = vec![ScreenCell::default(); usize_of(new_cols)];
        }

        self.damagescreen(cb);
        cb.resize(new_rows, new_cols);
    }
}

/// How many cells are non-blank: the column after the last non-blank cell.
fn line_popcount(buffer: &[Cell], row: i32, cols: i32) -> i32 {
    let start = usize_of(row) * usize_of(cols);
    buffer
        .get(start..start + usize_of(cols))
        .and_then(|r| r.iter().rposition(|c| c.schar != 0))
        .map_or(0, |i| i as i32 + 1)
}

/// Expand `dst` to contain `src` as well.
fn rect_expand(dst: &mut Rect, src: &Rect) {
    dst.start_row = dst.start_row.min(src.start_row);
    dst.start_col = dst.start_col.min(src.start_col);
    dst.end_row = dst.end_row.max(src.end_row);
    dst.end_col = dst.end_col.max(src.end_col);
}

/// Clip `dst` to `bounds`, never negatively sized.
fn rect_clip(dst: &mut Rect, bounds: &Rect) {
    dst.start_row = dst.start_row.max(bounds.start_row);
    dst.start_col = dst.start_col.max(bounds.start_col);
    dst.end_row = dst.end_row.min(bounds.end_row);
    dst.end_col = dst.end_col.min(bounds.end_col);
    dst.end_row = dst.end_row.max(dst.start_row);
    dst.end_col = dst.end_col.max(dst.start_col);
}

/// True if `small` is contained entirely within `big`.
fn rect_contains(big: &Rect, small: &Rect) -> bool {
    small.start_row >= big.start_row
        && small.start_col >= big.start_col
        && small.end_row <= big.end_row
        && small.end_col <= big.end_col
}

/// True if the rectangles overlap at all.
fn rect_intersects(a: &Rect, b: &Rect) -> bool {
    !(a.start_row > b.end_row
        || b.start_row > a.end_row
        || a.start_col > b.end_col
        || b.start_col > a.end_col)
}

/// Routes state callbacks into a [`Screen`] (`state_cbs` of screen.c).
pub struct ScreenDispatch<'a, C> {
    scr: &'a mut Screen,
    cb: &'a mut C,
}

impl<C: ScreenCallbacks> StateCallbacks for ScreenDispatch<'_, C> {
    fn putglyph(&mut self, info: &GlyphInfo<'_>, pos: Pos) -> bool {
        let g = info.grapheme;
        let schar = if g.len() <= 4 {
            schar_pack(g)
        } else {
            self.cb.schar_from_buf(g)
        };
        self.scr.putglyph(self.cb, schar, info, pos);
        true
    }
    fn putascii_run(&mut self, bytes: &[u8], protected_cell: bool, dwl: bool, dhl: u8, pos: Pos) {
        self.scr
            .putascii_run(self.cb, bytes, protected_cell, dwl, dhl, pos);
    }
    fn movecursor(&mut self, pos: Pos, oldpos: Pos, visible: bool) -> bool {
        self.cb.movecursor(pos, oldpos, visible);
        true
    }
    fn scrollrect(
        &mut self,
        rect: Rect,
        downward: i32,
        rightward: i32,
        lines: &[LineInfo],
    ) -> bool {
        self.scr
            .scrollrect(self.cb, rect, downward, rightward, lines);
        true
    }
    fn erase(&mut self, rect: Rect, selective: bool, lines: &[LineInfo]) -> bool {
        self.scr.erase_internal(rect, selective, lines);
        self.scr.damagerect(self.cb, rect);
        true
    }
    fn setpenattr(&mut self, attr: Attr, val: &Value) {
        self.scr.setpenattr(attr, val);
    }
    fn settermprop(&mut self, prop: Prop, val: &PropValue<'_>) -> bool {
        self.scr.settermprop(self.cb, prop, val)
    }
    fn bell(&mut self) {
        self.cb.bell();
    }
    fn resize(&mut self, rows: i32, cols: i32, fields: &mut StateFields) -> bool {
        self.scr.resize(self.cb, rows, cols, fields);
        true
    }
    fn theme(&mut self) -> Option<bool> {
        self.cb.theme()
    }
    fn setlineinfo(&mut self, row: i32, new: &LineInfo, old: &LineInfo) -> bool {
        self.scr.setlineinfo(self.cb, row, new, old);
        true
    }
    fn sb_clear(&mut self) -> bool {
        self.cb.sb_clear()
    }
    fn fallback_control(&mut self, control: u8) -> bool {
        self.cb.fallback_control(control)
    }
    fn fallback_csi(&mut self, leader: &[u8], args: &[i64], intermed: &[u8], command: u8) -> bool {
        self.cb.fallback_csi(leader, args, intermed, command)
    }
    fn fallback_osc(&mut self, command: i32, frag: StringFragment<'_>) -> bool {
        self.cb.fallback_osc(command, frag)
    }
    fn fallback_dcs(&mut self, command: &[u8], frag: StringFragment<'_>) -> bool {
        self.cb.fallback_dcs(command, frag)
    }
    fn fallback_apc(&mut self, frag: StringFragment<'_>) -> bool {
        self.cb.fallback_apc(frag)
    }
    fn fallback_pm(&mut self, frag: StringFragment<'_>) -> bool {
        self.cb.fallback_pm(frag)
    }
    fn fallback_sos(&mut self, frag: StringFragment<'_>) -> bool {
        self.cb.fallback_sos(frag)
    }
    fn selection_set(&mut self, mask: u16, frag: StringFragment<'_>) {
        self.cb.selection_set(mask, frag);
    }
    fn selection_query(&mut self, mask: u16) {
        self.cb.selection_query(mask);
    }
    fn output(&mut self, bytes: &[u8]) {
        self.cb.output(bytes);
    }
    fn pause(&self) -> bool {
        self.cb.pause()
    }
    fn take_pen_uri(&mut self) -> Option<i32> {
        self.cb.take_pen_uri()
    }
    fn is_composing(&mut self, prev: u32, c: u32, state: &mut i32) -> bool {
        self.cb.is_composing(prev, c, state)
    }
    fn cells(&mut self, grapheme: &[u8]) -> i32 {
        self.cb.cells(grapheme)
    }
}

/// A terminal: the state layer and the screen it drives (`VTerm` with its
/// state and screen obtained).
pub struct Vterm {
    pub state: State,
    pub screen: Screen,
}

impl Vterm {
    /// Wraps an existing state, like obtaining the screen after the state.
    pub fn with_state(state: State) -> Self {
        let screen = Screen::new(state.rows, state.cols);
        Self { state, screen }
    }

    /// `vterm_input_write`. See [`State::input_write`].
    pub fn input_write(&mut self, bytes: &[u8], cb: &mut impl ScreenCallbacks) -> Option<usize> {
        let mut d = ScreenDispatch {
            scr: &mut self.screen,
            cb,
        };
        self.state.input_write(bytes, &mut d)
    }

    /// Runs `f` on the state with the screen attached as its callbacks, for
    /// the state calls that take them (keyboard, mouse, focus, termprops).
    pub fn with_dispatch<C: ScreenCallbacks, R>(
        &mut self,
        cb: &mut C,
        f: impl FnOnce(&mut State, &mut ScreenDispatch<'_, C>) -> R,
    ) -> R {
        let mut d = ScreenDispatch {
            scr: &mut self.screen,
            cb,
        };
        f(&mut self.state, &mut d)
    }

    /// `vterm_set_size`.
    pub fn set_size(&mut self, rows: i32, cols: i32, cb: &mut impl ScreenCallbacks) {
        let mut d = ScreenDispatch {
            scr: &mut self.screen,
            cb,
        };
        self.state.set_size(rows, cols, &mut d);
    }

    /// `vterm_state_reset` with the screen attached.
    pub fn state_reset(&mut self, hard: bool, cb: &mut impl ScreenCallbacks) {
        let mut d = ScreenDispatch {
            scr: &mut self.screen,
            cb,
        };
        self.state.reset(hard, &mut d);
    }

    /// `vterm_screen_reset`.
    pub fn screen_reset(&mut self, hard: bool, cb: &mut impl ScreenCallbacks) {
        self.screen.clear_damage();
        self.state_reset(hard, cb);
        self.screen.flush_damage(cb);
    }
}

#[cfg(test)]
mod ascii_run_tests {
    use super::*;

    struct TestCb {
        damages: Vec<Rect>,
    }

    impl TestCb {
        fn new() -> Self {
            Self {
                damages: Vec::new(),
            }
        }
    }

    impl ScreenCallbacks for TestCb {
        fn damage(&mut self, rect: Rect) {
            self.damages.push(rect);
        }
        fn is_composing(&mut self, _prev: u32, c: u32, _state: &mut i32) -> bool {
            c == 0x0301
        }
        fn cells(&mut self, _grapheme: &[u8]) -> i32 {
            1
        }
        fn schar_from_buf(&mut self, _grapheme: &[u8]) -> u32 {
            0xff
        }
    }

    #[test]
    fn ascii_run_wraps_merges_damage_and_preserves_combining_boundary() {
        let mut vt = Vterm::with_state(State::new(4, 6));
        vt.state.set_utf8(true);
        let mut cb = TestCb::new();
        vt.screen_reset(true, &mut cb);
        vt.screen.set_damage_merge(&mut cb, DamageSize::Row);
        cb.damages.clear();

        // 10 ASCII bytes wrap across 6-col row 0 -> row 1 with continuation flag.
        vt.input_write(b"0123456789", &mut cb);
        vt.screen.flush_damage(&mut cb);
        assert_eq!(vt.state.get_cursorpos(), Pos { row: 1, col: 4 });
        assert!(vt.state.get_lineinfo(1).continuation);
        assert_eq!(
            cb.damages,
            vec![
                Rect {
                    start_row: 0,
                    end_row: 1,
                    start_col: 0,
                    end_col: 6,
                },
                Rect {
                    start_row: 1,
                    end_row: 2,
                    start_col: 0,
                    end_col: 4,
                },
            ]
        );
        for (i, ch) in b"012345".iter().enumerate() {
            let cell = vt
                .screen
                .get_cell(Pos {
                    row: 0,
                    col: i as i32,
                })
                .unwrap();
            assert_eq!(cell.schar, schar_pack(&[*ch]));
        }

        // ASCII followed immediately by U+0301 combining acute accent must merge onto 'e'.
        vt.input_write(b"\r\nhi e\xcc\x81!", &mut cb);
        vt.screen.flush_damage(&mut cb);
        let e_cell = vt.screen.get_cell(Pos { row: 2, col: 3 }).unwrap();
        assert_eq!(e_cell.schar, schar_pack(b"e\xcc\x81"));
        let bang = vt.screen.get_cell(Pos { row: 2, col: 4 }).unwrap();
        assert_eq!(bang.schar, schar_pack(b"!"));
    }

    #[test]
    fn ascii_run_matches_bytewise_feed_across_modes_and_damage_merges() {
        // Exercises pure ASCII runs, autowrap boundary, !autowrap (DECAWM off),
        // insert mode (IRM), DEC special graphics charset, SGR color changes,
        // combining marks, and scrolling — verifying identical damage callback
        // sequence and final screen cells between bulk and 1-byte-at-a-time feed.
        let corpus: &[u8] = concat!(
            "hello world!\r\n",
            "\x1b[31mred_ascii_run_0123456789\x1b[0m\r\n",
            "\x1b[?7lnowrap_overflow_xyz\x1b[?7h\r\n",
            "abcd\x1b[2D\x1b[4hXY\x1b[4l\r\n",
            "\x1b(0lqqqk\x1b(Bplain\r\n",
            "mix e\u{0301} ok\r\n",
        )
        .as_bytes();

        for merge in [DamageSize::Cell, DamageSize::Row, DamageSize::Scroll] {
            let mut bulk = Vterm::with_state(State::new(6, 12));
            bulk.state.set_utf8(true);
            let mut bulk_cb = TestCb::new();
            bulk.screen_reset(true, &mut bulk_cb);
            bulk.screen.set_damage_merge(&mut bulk_cb, merge);
            bulk_cb.damages.clear();
            bulk.input_write(corpus, &mut bulk_cb);
            bulk.screen.flush_damage(&mut bulk_cb);

            let mut bytewise = Vterm::with_state(State::new(6, 12));
            bytewise.state.set_utf8(true);
            let mut byte_cb = TestCb::new();
            bytewise.screen_reset(true, &mut byte_cb);
            bytewise.screen.set_damage_merge(&mut byte_cb, merge);
            byte_cb.damages.clear();
            for b in corpus {
                bytewise.input_write(std::slice::from_ref(b), &mut byte_cb);
            }
            bytewise.screen.flush_damage(&mut byte_cb);

            assert_eq!(
                bulk_cb.damages, byte_cb.damages,
                "damage sequence differed for {merge:?}"
            );
            assert_eq!(bulk.state.get_cursorpos(), bytewise.state.get_cursorpos());
            for row in 0..6 {
                assert_eq!(
                    bulk.state.get_lineinfo(row).continuation,
                    bytewise.state.get_lineinfo(row).continuation
                );
                for col in 0..12 {
                    let pos = Pos { row, col };
                    let a = bulk.screen.get_cell(pos).unwrap();
                    let b = bytewise.screen.get_cell(pos).unwrap();
                    assert_eq!(a.schar, b.schar, "schar mismatch at {pos:?} ({merge:?})");
                    assert_eq!(a.width, b.width, "width mismatch at {pos:?} ({merge:?})");
                    assert_eq!(a.attrs, b.attrs, "attrs mismatch at {pos:?} ({merge:?})");
                    assert_eq!(a.fg, b.fg, "fg mismatch at {pos:?} ({merge:?})");
                    assert_eq!(a.bg, b.bg, "bg mismatch at {pos:?} ({merge:?})");
                    assert_eq!(a.uri, b.uri, "uri mismatch at {pos:?} ({merge:?})");
                }
            }
        }
    }

    #[test]
    fn ascii_run_cell_damage_merge_emits_per_cell_rects() {
        let mut vt = Vterm::with_state(State::new(2, 8));
        let mut cb = TestCb::new();
        vt.screen_reset(true, &mut cb);
        vt.screen.set_damage_merge(&mut cb, DamageSize::Cell);
        cb.damages.clear();

        vt.input_write(b"abc", &mut cb);
        assert_eq!(cb.damages.len(), 3);
        assert_eq!(
            cb.damages[2],
            Rect {
                start_row: 0,
                end_row: 1,
                start_col: 2,
                end_col: 3,
            }
        );
    }
}
