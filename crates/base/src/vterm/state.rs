//! Terminal state, ported from libvterm `state.c`, plus the parts of `vterm.c`
//! it needs (the output formatters and `vterm_scroll_rect`).
//!
//! [`State`] also owns what libvterm keeps in `VTerm` for this layer: the
//! parser, the size and the UTF-8 / 8-bit-controls modes. The host receives
//! everything through [`StateCallbacks`].

use super::encoding::{
    Encoding, EncodingInstance, EncodingType, lookup_encoding, printable_ascii_len,
};
use super::parser::{
    CSI_ARG_FLAG_MORE, CSI_ARG_MASK, CSI_ARG_MISSING, Parser, ParserCallbacks, StringFragment,
    Terminator,
};
use super::pen::{Attr, Color, Pen, Value};

/// Primary Device Attributes (DA1) response (`vterm_primary_device_attr`).
pub const PRIMARY_DEVICE_ATTR: &str = "61;22;52";

pub const VTERM_VERSION_MAJOR: i32 = 0;
pub const VTERM_VERSION_MINOR: i32 = 3;

/// `VTerm.tmpbuffer_len` default. Formatted output of this length or more is dropped.
const TMPBUFFER_LEN: usize = 4096;
/// Codepoints decoded per text callback (`tmpbuffer_len / sizeof(uint32_t)`).
const MAX_POINTS: usize = TMPBUFFER_LEN / 4;
/// `MAX_SCHAR_SIZE`: the C grapheme buffer size. Bytes are appended only while
/// the grapheme is shorter than this minus 4.
const MAX_SCHAR_SIZE: usize = 32;
/// Grapheme scratch buffer.
const GRAPHEME_BUF_LEN: usize = 40;

const ESC: u8 = 0x1b;
pub const C1_DCS: u8 = 0x90;
pub const C1_CSI: u8 = 0x9b;

pub const BUFIDX_PRIMARY: usize = 0;
pub const BUFIDX_ALTSCREEN: usize = 1;

pub const KEY_ENCODING_DISAMBIGUATE: i32 = 0x1;
pub const KEY_ENCODING_REPORT_EVENTS: i32 = 0x2;
pub const KEY_ENCODING_REPORT_ALTERNATE: i32 = 0x4;
pub const KEY_ENCODING_REPORT_ALL_KEYS: i32 = 0x8;
pub const KEY_ENCODING_REPORT_ASSOCIATED: i32 = 0x10;

pub const SELECTION_CLIPBOARD: u16 = 1 << 0;
pub const SELECTION_PRIMARY: u16 = 1 << 1;
pub const SELECTION_SECONDARY: u16 = 1 << 2;
pub const SELECTION_SELECT: u16 = 1 << 3;
/// Also CUT1 .. CUT7 by shifting left.
pub const SELECTION_CUT0: u16 = 1 << 4;

pub const CURSORSHAPE_BLOCK: i32 = 1;
pub const CURSORSHAPE_UNDERLINE: i32 = 2;
pub const CURSORSHAPE_BAR_LEFT: i32 = 3;

pub const PROP_MOUSE_NONE: i32 = 0;
pub const PROP_MOUSE_CLICK: i32 = 1;
pub const PROP_MOUSE_DRAG: i32 = 2;
pub const PROP_MOUSE_MOVE: i32 = 3;

pub const MOUSE_WANT_CLICK: i32 = 0x01;
pub const MOUSE_WANT_DRAG: i32 = 0x02;
pub const MOUSE_WANT_MOVE: i32 = 0x04;

/// `CSI_ARG`: the value without [`CSI_ARG_FLAG_MORE`].
pub fn csi_arg(a: i64) -> i64 {
    a & CSI_ARG_MASK
}

/// `CSI_ARG_HAS_MORE`.
pub fn csi_arg_has_more(a: i64) -> bool {
    (a & CSI_ARG_FLAG_MORE) != 0
}

/// `CSI_ARG_IS_MISSING`.
pub fn csi_arg_is_missing(a: i64) -> bool {
    csi_arg(a) == CSI_ARG_MISSING
}

/// `CSI_ARG` as a C `int` (the masked value always fits).
fn csi_int(a: i64) -> i32 {
    csi_arg(a) as i32
}

/// `CSI_ARG_OR`.
fn csi_arg_or(a: i64, def: i32) -> i32 {
    if csi_arg_is_missing(a) {
        def
    } else {
        csi_int(a)
    }
}

/// `CSI_ARG_COUNT`.
fn csi_arg_count(a: i64) -> i32 {
    let v = csi_arg(a);
    if v == CSI_ARG_MISSING || v == 0 {
        1
    } else {
        v as i32
    }
}

/// The second argument, or `def` when it is absent or missing.
fn csi_arg1_or(args: &[i64], def: i32) -> i32 {
    match args.get(1) {
        Some(&a) if !csi_arg_is_missing(a) => csi_int(a),
        _ => def,
    }
}

fn usize_of(n: i32) -> usize {
    usize::try_from(n).unwrap_or(0)
}

/// Encodes `c` like nvim's `utf_char2bytes`, using the 5- and 6-byte forms
/// above U+1FFFFF. `buf` must hold at least 6 bytes.
fn char2bytes(c: u32, buf: &mut [u8]) -> usize {
    if c < 0x80 {
        buf[0] = c as u8;
        return 1;
    }
    let (len, lead) = if c < 0x800 {
        (2, 0xc0)
    } else if c < 0x1_0000 {
        (3, 0xe0)
    } else if c < 0x20_0000 {
        (4, 0xf0)
    } else if c < 0x400_0000 {
        (5, 0xf8)
    } else {
        (6, 0xfc)
    };
    buf[0] = (lead + (c >> (6 * (len - 1)))) as u8;
    for (i, b) in buf.iter_mut().enumerate().take(len).skip(1) {
        *b = (0x80 + ((c >> (6 * (len - 1 - i))) & 0x3f)) as u8;
    }
    len
}

fn unbase64one(c: u8) -> u8 {
    match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => 0xff,
    }
}

/// `VTermPos`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pos {
    pub row: i32,
    pub col: i32,
}

/// `VTermRect`: half-open row and column ranges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub start_row: i32,
    pub end_row: i32,
    pub start_col: i32,
    pub end_col: i32,
}

/// `VTermLineInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LineInfo {
    /// DECDWL or DECDHL line.
    pub doublewidth: bool,
    /// DECDHL line (1 = top, 2 = bottom).
    pub doubleheight: u8,
    /// The line is a flow continuation of the previous one.
    pub continuation: bool,
}

/// `VTermGlyphInfo`. The glyph is the UTF-8 bytes of one grapheme.
#[derive(Clone, Copy, Debug)]
pub struct GlyphInfo<'a> {
    pub grapheme: &'a [u8],
    pub width: i32,
    /// DECSCA-protected against DECSEL/DECSED.
    pub protected_cell: bool,
    /// DECDWL or DECDHL double-width line.
    pub dwl: bool,
    /// DECDHL double-height line (1 = top, 2 = bottom).
    pub dhl: u8,
}

/// `VTermProp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    CursorVisible = 1,
    CursorBlink = 2,
    AltScreen = 3,
    Title = 4,
    IconName = 5,
    Reverse = 6,
    CursorShape = 7,
    Mouse = 8,
    FocusReport = 9,
    ThemeUpdates = 10,
    SyncOutput = 11,
}

/// `VTermValue` as used for terminal properties.
#[derive(Clone, Copy, Debug)]
pub enum PropValue<'a> {
    Bool(bool),
    Int(i32),
    Str(StringFragment<'a>),
}

impl PropValue<'_> {
    /// The integer member of the C union (`boolean` and `number` share it).
    pub fn int(&self) -> i32 {
        match *self {
            Self::Bool(b) => i32::from(b),
            Self::Int(n) => n,
            Self::Str(_) => 0,
        }
    }
}

/// `VTermStateFields`: what the `resize` callback may replace.
#[derive(Clone, Debug, Default)]
pub struct StateFields {
    pub pos: Pos,
    pub lineinfos: [Vec<LineInfo>; 2],
}

/// Kitty keyboard protocol flags (`VTermKeyEncodingFlags`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyEncodingFlags {
    pub disambiguate: bool,
    pub report_events: bool,
    pub report_alternate: bool,
    pub report_all_keys: bool,
    pub report_associated: bool,
}

/// `struct VTermKeyEncodingStack`.
#[derive(Clone, Copy, Debug)]
pub struct KeyEncodingStack {
    pub items: [KeyEncodingFlags; 16],
    /// Number of items in the stack: at least 1, at most `items.len()`.
    pub size: u8,
}

impl Default for KeyEncodingStack {
    fn default() -> Self {
        Self {
            items: [KeyEncodingFlags::default(); 16],
            size: 1,
        }
    }
}

impl KeyEncodingStack {
    /// The flags in effect (the top of the stack).
    pub fn top(&self) -> KeyEncodingFlags {
        let i = usize::from(self.size.max(1)) - 1;
        self.items.get(i).copied().unwrap_or_default()
    }
}

/// Mouse reporting protocol.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseProtocol {
    #[default]
    X10,
    Utf8,
    Sgr,
    Rxvt,
}

/// `VTermState.mode`. One-bit fields are bools; `cursor_shape` keeps 2 bits.
#[derive(Clone, Copy, Debug, Default)]
pub struct Modes {
    /// Read by the keyboard encoder.
    #[cfg_attr(test, allow(dead_code))]
    pub keypad: bool,
    pub cursor: bool,
    pub autowrap: bool,
    pub insert: bool,
    pub newline: bool,
    pub cursor_visible: bool,
    pub cursor_blink: bool,
    pub cursor_shape: u8,
    pub alt_screen: bool,
    pub origin: bool,
    pub screen: bool,
    pub leftrightmargin: bool,
    pub bracketpaste: bool,
    pub report_focus: bool,
    pub theme_updates: bool,
    pub synchronized_output: bool,
}

/// State saved by DECSC and DEC modes 1048/1049.
#[derive(Clone, Copy, Debug, Default)]
pub struct Saved {
    pub pos: Pos,
    pub pen: Pen,
    pub cursor_visible: bool,
    pub cursor_blink: bool,
    pub cursor_shape: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SelectionState {
    #[default]
    Initial,
    Selected,
    Query,
    SetInitial,
    Set,
    Invalid,
}

/// OSC 52 parse state that spans fragments (`tmp.selection`).
#[derive(Clone, Copy, Debug, Default)]
struct TmpSelection {
    mask: u16,
    state: SelectionState,
    recvpartial: u32,
}

/// Receivers for state changes (`VTermStateCallbacks`, the fallbacks, the
/// selection callbacks and the output function). Each default does what the C
/// does when that callback pointer is NULL.
pub trait StateCallbacks {
    fn putglyph(&mut self, _info: &GlyphInfo<'_>, _pos: Pos) -> bool {
        false
    }
    /// Batch-write a single-row run of printable ASCII (`0x20..=0x7e`) bytes,
    /// each 1 cell wide, starting at `pos`. Default falls back to per-glyph
    /// `putglyph` so custom state recorders see identical callbacks.
    fn putascii_run(&mut self, bytes: &[u8], protected_cell: bool, dwl: bool, dhl: u8, pos: Pos) {
        for (idx, &b) in bytes.iter().enumerate() {
            let buf = [b];
            let info = GlyphInfo {
                grapheme: &buf,
                width: 1,
                protected_cell,
                dwl,
                dhl,
            };
            self.putglyph(
                &info,
                Pos {
                    row: pos.row,
                    col: pos.col.wrapping_add(idx as i32),
                },
            );
        }
    }
    fn movecursor(&mut self, _pos: Pos, _oldpos: Pos, _visible: bool) -> bool {
        false
    }
    /// Returning false falls back to `moverect` plus `erase`. `lines` is the
    /// line info of the buffer in use, already scrolled.
    fn scrollrect(
        &mut self,
        _rect: Rect,
        _downward: i32,
        _rightward: i32,
        _lines: &[LineInfo],
    ) -> bool {
        false
    }
    fn moverect(&mut self, _dest: Rect, _src: Rect) -> bool {
        false
    }
    /// `lines` is the line info of the buffer in use.
    fn erase(&mut self, _rect: Rect, _selective: bool, _lines: &[LineInfo]) -> bool {
        false
    }
    fn initpen(&mut self) {}
    fn setpenattr(&mut self, _attr: Attr, _val: &Value) {}
    /// Returning false rejects the value: the state does not store it.
    fn settermprop(&mut self, _prop: Prop, _val: &PropValue<'_>) -> bool {
        true
    }
    fn bell(&mut self) {}
    /// Returning true means a resize callback exists: the state then takes
    /// `fields` back as the callback left them, as the C always does when the
    /// callback is set. Returning false means there is none; the state then
    /// sizes its own line info.
    fn resize(&mut self, _rows: i32, _cols: i32, _fields: &mut StateFields) -> bool {
        false
    }
    /// `Some(dark)` when the host knows its theme.
    fn theme(&mut self) -> Option<bool> {
        None
    }
    /// Returning true stores the new line info.
    fn setlineinfo(&mut self, _row: i32, _new: &LineInfo, _old: &LineInfo) -> bool {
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

    /// OSC 52 data, decoded from base64.
    fn selection_set(&mut self, _mask: u16, _frag: StringFragment<'_>) {}
    fn selection_query(&mut self, _mask: u16) {}

    /// Bytes to send back to the application (`VTerm.outfunc`).
    fn output(&mut self, _bytes: &[u8]) {}
    /// See [`ParserCallbacks::pause`].
    fn pause(&self) -> bool {
        false
    }

    /// A URI the OSC fallback asked to set on the pen. The C host calls
    /// `vterm_state_set_penattr(VTERM_ATTR_URI)` from inside its OSC callback;
    /// here the state applies it once the callback has returned.
    fn take_pen_uri(&mut self) -> Option<i32> {
        None
    }

    /// `utf_iscomposing`: whether `c` continues the grapheme that ends in `prev`.
    fn is_composing(&mut self, prev: u32, c: u32, state: &mut i32) -> bool;
    /// `utf_ptr2cells_len`: display width of one grapheme.
    fn cells(&mut self, grapheme: &[u8]) -> i32;
}

/// Terminal state (`VTermState`, plus the `VTerm` fields this layer uses).
pub struct State {
    /// Boxed so a write can move it out while [`Dispatch`] borrows the rest;
    /// `None` only during `input_write`/`set_size`.
    pub parser: Option<Box<Parser>>,
    pub rows: i32,
    pub cols: i32,
    /// `VTerm.mode.utf8`.
    pub utf8: bool,
    /// `VTerm.mode.ctrl8bit`: send 8-bit C1 controls.
    pub ctrl8bit: bool,

    /// Current cursor position.
    pub pos: Pos,
    /// On the phantom column past the last one, wrapping deferred.
    pub at_phantom: bool,

    pub scrollregion_top: i32,
    /// -1 means unbounded.
    pub scrollregion_bottom: i32,
    pub scrollregion_left: i32,
    /// -1 means unbounded.
    pub scrollregion_right: i32,

    /// Bit vector of tab stops.
    tabstops: Vec<u8>,

    /// Primary and alternate screen line info.
    pub lineinfos: [Vec<LineInfo>; 2],
    /// The buffer in use (`VTermState.lineinfo`). It follows the alternate
    /// screen property and resizes; `reset` leaves it alone.
    lineinfo: usize,

    // Mouse state, used by the input encoders.
    #[cfg_attr(test, allow(dead_code))]
    pub mouse_col: i32,
    #[cfg_attr(test, allow(dead_code))]
    pub mouse_row: i32,
    #[cfg_attr(test, allow(dead_code))]
    pub mouse_buttons: i32,
    pub mouse_flags: i32,
    pub mouse_protocol: MouseProtocol,

    // Last glyph output, for Unicode recombining purposes.
    grapheme_buf: [u8; GRAPHEME_BUF_LEN],
    grapheme_len: usize,
    /// Last added codepoint.
    grapheme_last: u32,
    grapheme_state: i32,
    /// The width of the glyph above.
    combine_width: i32,
    /// Position before movement.
    combine_pos: Pos,

    pub mode: Modes,

    encoding: [EncodingInstance; 4],
    encoding_utf8: EncodingInstance,
    gl_set: usize,
    gr_set: usize,
    gsingle_set: usize,

    pub pen: Pen,
    pub default_fg: Color,
    pub default_bg: Color,
    /// The 8 ANSI colours and the 8 high-bright ones.
    pub colors: [Color; 16],
    pub bold_is_highbright: bool,

    pub protected_cell: bool,

    pub saved: Saved,

    /// DECRQSS request being collected (`tmp.decrqss`).
    decrqss: [u8; 4],
    tmp_selection: TmpSelection,
    /// OSC 52 decode buffer; `Some` once selection callbacks are enabled.
    selection_buffer: Option<Vec<u8>>,

    /// One stack for the primary screen and one for the alternate screen.
    pub key_encoding_stacks: [KeyEncodingStack; 2],

    /// Scratch space for decoded codepoints.
    codepoints: Vec<u32>,
}

/// Feeds parser events into a [`State`].
struct Dispatch<'a, C> {
    st: &'a mut State,
    cb: &'a mut C,
}

impl<C: StateCallbacks> ParserCallbacks for Dispatch<'_, C> {
    fn text(&mut self, bytes: &[u8]) -> usize {
        self.st.on_text(bytes, self.cb)
    }
    fn control(&mut self, control: u8) {
        self.st.on_control(control, self.cb);
    }
    fn escape(&mut self, bytes: &[u8]) {
        self.st.on_escape(bytes, self.cb);
    }
    fn csi(&mut self, leader: &[u8], args: &[i64], intermed: &[u8], command: u8) {
        self.st.on_csi(leader, args, intermed, command, self.cb);
    }
    fn osc(&mut self, command: i32, frag: StringFragment<'_>) {
        self.st.on_osc(command, frag, self.cb);
    }
    fn dcs(&mut self, command: &[u8], frag: StringFragment<'_>) {
        self.st.on_dcs(command, frag, self.cb);
    }
    fn apc(&mut self, frag: StringFragment<'_>) {
        self.cb.fallback_apc(frag);
    }
    fn pm(&mut self, frag: StringFragment<'_>) {
        self.cb.fallback_pm(frag);
    }
    fn sos(&mut self, frag: StringFragment<'_>) {
        self.cb.fallback_sos(frag);
    }
    fn resize(&mut self, rows: i32, cols: i32) {
        self.st.on_resize(rows, cols, self.cb);
    }
    fn pause(&self) -> bool {
        self.cb.pause()
    }
}

impl State {
    /// `vterm_new` followed by `vterm_obtain_state`. Like the C, the modes,
    /// pen and character sets are only set up by [`State::reset`].
    pub fn new(rows: i32, cols: i32) -> Self {
        let lines = vec![LineInfo::default(); usize_of(rows)];
        let mut st = Self {
            parser: Some(Box::new(Parser::new())),
            rows,
            cols,
            utf8: false,
            ctrl8bit: false,
            pos: Pos::default(),
            at_phantom: false,
            scrollregion_top: 0,
            scrollregion_bottom: 0,
            scrollregion_left: 0,
            scrollregion_right: 0,
            tabstops: vec![0; usize_of(cols).div_ceil(8)],
            lineinfos: [lines.clone(), lines],
            lineinfo: BUFIDX_PRIMARY,
            mouse_col: 0,
            mouse_row: 0,
            mouse_buttons: 0,
            mouse_flags: 0,
            mouse_protocol: MouseProtocol::X10,
            grapheme_buf: [0; GRAPHEME_BUF_LEN],
            grapheme_len: 0,
            grapheme_last: 0,
            grapheme_state: 0,
            combine_width: 0,
            combine_pos: Pos { row: -1, col: 0 },
            mode: Modes::default(),
            encoding: [EncodingInstance::new(Encoding::UsAscii); 4],
            encoding_utf8: EncodingInstance::new(Encoding::Utf8),
            gl_set: 0,
            gr_set: 0,
            gsingle_set: 0,
            pen: Pen::default(),
            default_fg: Color::default(),
            default_bg: Color::default(),
            colors: [Color::default(); 16],
            bold_is_highbright: false,
            protected_cell: false,
            saved: Saved::default(),
            decrqss: [0; 4],
            tmp_selection: TmpSelection::default(),
            selection_buffer: None,
            key_encoding_stacks: [KeyEncodingStack::default(); 2],
            codepoints: Vec::new(),
        };
        st.newpen();
        st
    }

    /// `vterm_set_utf8`.
    pub fn set_utf8(&mut self, utf8: bool) {
        self.utf8 = utf8;
        if let Some(p) = self.parser.as_deref_mut() {
            p.utf8 = utf8;
        }
    }

    /// `vterm_input_write`. Returns the number of bytes consumed when it stopped, see
    /// [`Parser::feed`].
    pub fn input_write(&mut self, bytes: &[u8], cb: &mut impl StateCallbacks) -> Option<usize> {
        let mut parser = self.parser.take()?;
        let stopped = parser.feed(bytes, &mut Dispatch { st: self, cb });
        self.parser = Some(parser);
        stopped
    }

    /// See [`Parser::end_sequence`].
    pub fn end_sequence(&mut self) {
        if let Some(parser) = &mut self.parser {
            parser.end_sequence();
        }
    }

    /// `vterm_set_size`. Sizes below 1 are ignored.
    pub fn set_size(&mut self, rows: i32, cols: i32, cb: &mut impl StateCallbacks) {
        if let Some(mut parser) = self.parser.take() {
            parser.resize(rows, cols, &mut Dispatch { st: self, cb });
            self.parser = Some(parser);
        }
    }

    /// `vterm_state_set_bold_highbright`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn set_bold_highbright(&mut self, on: bool) {
        self.bold_is_highbright = on;
    }

    /// `vterm_state_set_selection_callbacks`: enables OSC 52 with a decode
    /// buffer of `buflen` bytes.
    pub fn set_selection_callbacks(&mut self, buflen: usize) {
        self.selection_buffer = Some(vec![0; buflen]);
    }

    /// `vterm_state_get_cursorpos`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn get_cursorpos(&self) -> Pos {
        self.pos
    }

    /// `vterm_state_get_lineinfo`, for the buffer in use.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn get_lineinfo(&self, row: i32) -> LineInfo {
        self.lineinfo_at(row)
    }

    // ---- small helpers -------------------------------------------------

    fn lineinfo_at(&self, row: i32) -> LineInfo {
        usize::try_from(row)
            .ok()
            .and_then(|r| self.lineinfos[self.lineinfo].get(r))
            .copied()
            .unwrap_or_default()
    }

    fn lineinfo_mut(&mut self, row: i32) -> Option<&mut LineInfo> {
        let r = usize::try_from(row).ok()?;
        self.lineinfos[self.lineinfo].get_mut(r)
    }

    /// `SCROLLREGION_BOTTOM`.
    fn region_bottom(&self) -> i32 {
        if self.scrollregion_bottom > -1 {
            self.scrollregion_bottom
        } else {
            self.rows
        }
    }

    /// `SCROLLREGION_LEFT`.
    fn region_left(&self) -> i32 {
        if self.mode.leftrightmargin {
            self.scrollregion_left
        } else {
            0
        }
    }

    /// `SCROLLREGION_RIGHT`.
    fn region_right(&self) -> i32 {
        if self.mode.leftrightmargin && self.scrollregion_right > -1 {
            self.scrollregion_right
        } else {
            self.cols
        }
    }

    /// `ROWWIDTH`.
    fn row_width(&self, row: i32) -> i32 {
        if self.lineinfo_at(row).doublewidth {
            self.cols / 2
        } else {
            self.cols
        }
    }

    /// `THISROWWIDTH`.
    fn this_row_width(&self) -> i32 {
        self.row_width(self.pos.row)
    }

    fn screen_index(&self) -> usize {
        if self.mode.alt_screen {
            BUFIDX_ALTSCREEN
        } else {
            BUFIDX_PRIMARY
        }
    }

    fn set_col_tabstop(&mut self, col: i32) {
        let mask = 1u8 << (col & 7);
        if let Some(b) = usize::try_from(col >> 3)
            .ok()
            .and_then(|i| self.tabstops.get_mut(i))
        {
            *b |= mask;
        }
    }

    fn clear_col_tabstop(&mut self, col: i32) {
        let mask = 1u8 << (col & 7);
        if let Some(b) = usize::try_from(col >> 3)
            .ok()
            .and_then(|i| self.tabstops.get_mut(i))
        {
            *b &= !mask;
        }
    }

    fn is_col_tabstop(&self, col: i32) -> bool {
        let mask = 1u8 << (col & 7);
        usize::try_from(col >> 3)
            .ok()
            .and_then(|i| self.tabstops.get(i))
            .is_some_and(|b| (b & mask) != 0)
    }

    fn is_cursor_in_scrollregion(&self) -> bool {
        (self.scrollregion_top..self.region_bottom()).contains(&self.pos.row)
            && (self.region_left()..self.region_right()).contains(&self.pos.col)
    }

    // ---- output (vterm.c) ----------------------------------------------

    fn push_ctrl_prefix(&self, buf: &mut Vec<u8>, ctrl: u8) {
        if ctrl >= 0x80 && !self.ctrl8bit {
            buf.push(ESC);
            buf.push(ctrl - 0x40);
        } else {
            buf.push(ctrl);
        }
    }

    /// `vterm_push_output_sprintf_ctrl`: a C1 control (7-bit `ESC x` unless
    /// 8-bit controls are on) followed by `body`.
    pub fn push_output_ctrl(&self, cb: &mut impl StateCallbacks, ctrl: u8, body: &[u8]) {
        let mut buf = Vec::with_capacity(body.len() + 2);
        self.push_ctrl_prefix(&mut buf, ctrl);
        buf.extend_from_slice(body);
        if buf.len() >= TMPBUFFER_LEN {
            return;
        }
        cb.output(&buf);
    }

    /// `vterm_push_output_sprintf_str`: optional C1 control (`ctrl` 0 for
    /// none), `body`, then ST when `term` is set.
    pub fn push_output_str(&self, cb: &mut impl StateCallbacks, ctrl: u8, term: bool, body: &[u8]) {
        let mut buf = Vec::with_capacity(body.len() + 4);
        if ctrl != 0 {
            self.push_ctrl_prefix(&mut buf, ctrl);
        }
        buf.extend_from_slice(body);
        if term {
            if self.ctrl8bit {
                buf.push(0x9c);
            } else {
                buf.extend_from_slice(b"\x1b\\");
            }
        }
        if buf.len() >= TMPBUFFER_LEN {
            return;
        }
        cb.output(&buf);
    }

    // ---- callback wrappers ---------------------------------------------

    fn putglyph(&self, cb: &mut impl StateCallbacks, grapheme: &[u8], width: i32, pos: Pos) {
        let li = self.lineinfo_at(pos.row);
        let info = GlyphInfo {
            grapheme,
            width,
            protected_cell: self.protected_cell,
            dwl: li.doublewidth,
            dhl: li.doubleheight,
        };
        cb.putglyph(&info, pos);
    }

    fn updatecursor(&mut self, cb: &mut impl StateCallbacks, oldpos: Pos, cancel_phantom: bool) {
        if self.pos == oldpos {
            return;
        }
        if cancel_phantom {
            self.at_phantom = false;
        }
        cb.movecursor(self.pos, oldpos, self.mode.cursor_visible);
    }

    fn erase(&mut self, cb: &mut impl StateCallbacks, rect: Rect, selective: bool) {
        if rect.end_col == self.cols {
            // If we're erasing the final cells of any lines, cancel the
            // continuation marker on the subsequent line.
            let mut row = rect.start_row.wrapping_add(1);
            while row < rect.end_row.wrapping_add(1) && row < self.rows {
                if let Some(li) = self.lineinfo_mut(row) {
                    li.continuation = false;
                }
                row += 1;
            }
        }
        cb.erase(rect, selective, &self.lineinfos[self.lineinfo]);
    }

    fn scroll(&mut self, cb: &mut impl StateCallbacks, rect: Rect, downward: i32, rightward: i32) {
        if downward == 0 && rightward == 0 {
            return;
        }
        let mut downward = downward;
        let mut rightward = rightward;

        let rows = rect.end_row.wrapping_sub(rect.start_row);
        if downward > rows {
            downward = rows;
        } else if downward < rows.wrapping_neg() {
            downward = rows.wrapping_neg();
        }

        let cols = rect.end_col.wrapping_sub(rect.start_col);
        if rightward > cols {
            rightward = cols;
        } else if rightward < cols.wrapping_neg() {
            rightward = cols.wrapping_neg();
        }

        // Update lineinfo if full line
        if rect.start_col == 0 && rect.end_col == self.cols && rightward == 0 {
            let height = rows.wrapping_sub(downward.wrapping_abs());
            let lines = &mut self.lineinfos[self.lineinfo];
            if downward > 0 {
                move_lines(lines, rect.start_row + downward, rect.start_row, height);
                clear_lines(lines, rect.end_row - downward, rect.end_row);
            } else {
                move_lines(lines, rect.start_row, rect.start_row - downward, height);
                clear_lines(lines, rect.start_row, rect.start_row - downward);
            }
        }

        let lines = &self.lineinfos[self.lineinfo];
        if cb.scrollrect(rect, downward, rightward, lines) {
            return;
        }
        match scroll_parts(rect, downward, rightward) {
            ScrollParts::EraseAll(r) => {
                cb.erase(r, false, lines);
            }
            ScrollParts::Move { dest, src, erase } => {
                cb.moverect(dest, src);
                cb.erase(erase, false, lines);
            }
        }
    }

    fn linefeed(&mut self, cb: &mut impl StateCallbacks) {
        if self.pos.row == self.region_bottom() - 1 {
            let rect = Rect {
                start_row: self.scrollregion_top,
                end_row: self.region_bottom(),
                start_col: self.region_left(),
                end_col: self.region_right(),
            };
            self.scroll(cb, rect, 1, 0);
        } else if self.pos.row < self.rows - 1 {
            self.pos.row += 1;
        }
    }

    fn tab(&mut self, count: i32, direction: i32) {
        let mut count = count;
        while count > 0 {
            if direction > 0 {
                if self.pos.col >= self.this_row_width() - 1 {
                    return;
                }
                self.pos.col += 1;
            } else if direction < 0 {
                if self.pos.col < 1 {
                    return;
                }
                self.pos.col -= 1;
            }
            if self.is_col_tabstop(self.pos.col) {
                count -= 1;
            }
        }
    }

    fn set_lineinfo(
        &mut self,
        cb: &mut impl StateCallbacks,
        row: i32,
        force: bool,
        dwl: bool,
        dhl: u8,
    ) {
        let old = self.lineinfo_at(row);
        let info = LineInfo {
            doublewidth: dwl,
            doubleheight: dhl,
            ..old
        };
        let accepted = cb.setlineinfo(row, &info, &old);
        if !accepted && !force {
            return;
        }
        if let Some(li) = self.lineinfo_mut(row) {
            *li = info;
        }
    }

    fn settermprop_bool(&mut self, cb: &mut impl StateCallbacks, prop: Prop, v: bool) -> bool {
        self.set_termprop(prop, &PropValue::Bool(v), cb)
    }

    fn settermprop_int(&mut self, cb: &mut impl StateCallbacks, prop: Prop, v: i32) -> bool {
        self.set_termprop(prop, &PropValue::Int(v), cb)
    }

    fn settermprop_string(
        &mut self,
        cb: &mut impl StateCallbacks,
        prop: Prop,
        frag: StringFragment<'_>,
    ) -> bool {
        self.set_termprop(prop, &PropValue::Str(frag), cb)
    }

    fn savecursor(&mut self, cb: &mut impl StateCallbacks, save: bool) {
        if save {
            self.saved.pos = self.pos;
            self.saved.cursor_visible = self.mode.cursor_visible;
            self.saved.cursor_blink = self.mode.cursor_blink;
            self.saved.cursor_shape = self.mode.cursor_shape;
            self.savepen(true, cb);
        } else {
            let oldpos = self.pos;
            self.pos = self.saved.pos;

            let saved = self.saved;
            self.settermprop_bool(cb, Prop::CursorVisible, saved.cursor_visible);
            self.settermprop_bool(cb, Prop::CursorBlink, saved.cursor_blink);
            self.settermprop_int(cb, Prop::CursorShape, i32::from(saved.cursor_shape));

            self.savepen(false, cb);
            self.updatecursor(cb, oldpos, true);
        }
    }

    // ---- parser callbacks ----------------------------------------------

    fn on_text(&mut self, bytes: &[u8], cb: &mut impl StateCallbacks) -> usize {
        if let Some(eaten) = self.on_text_ascii_fast(bytes, cb) {
            return eaten;
        }
        let mut cp = std::mem::take(&mut self.codepoints);
        cp.clear();
        let eaten = self.text_inner(bytes, &mut cp, cb);
        self.codepoints = cp;
        eaten
    }

    /// Fast path for printable ASCII (`0x20..=0x7e`) runs in UTF-8 mode.
    ///
    /// Skips `Vec<u32>` decoding, `char2bytes`, `utf_iscomposing`, and
    /// `utf_ptr2cells_len` when every byte in the run is guaranteed 1-cell
    /// non-combining ASCII, dispatching row-sized chunks via `putascii_run`.
    fn on_text_ascii_fast(&mut self, bytes: &[u8], cb: &mut impl StateCallbacks) -> Option<usize> {
        if bytes.is_empty()
            || self.gsingle_set != 0
            || self.mode.insert
            || !self.mode.autowrap
            || self.encoding[self.gl_set].enc != Encoding::Utf8
            || !self.encoding_utf8.is_utf8_idle()
            || self.this_row_width() <= 0
        {
            return None;
        }

        let first = bytes[0];
        if !(0x20..0x7f).contains(&first) {
            return None;
        }

        // If the cursor is immediately after a previous non-ASCII glyph, let the
        // slow path run `cb.is_composing` (e.g. a Unicode Prepend character).
        if self.pos.row == self.combine_pos.row
            && (self.combine_pos.col..=self.combine_pos.col.wrapping_add(self.combine_width))
                .contains(&self.pos.col)
            && !(0x20..0x7f).contains(&self.grapheme_last)
        {
            return None;
        }

        let limit = bytes.len().min(MAX_POINTS);
        let run = printable_ascii_len(&bytes[..limit]);
        // Only take the fast path when the entire chunk (up to MAX_POINTS, or
        // up to a C0/DEL byte where decode_utf8 also stops) is printable ASCII.
        // Mixed ASCII + non-ASCII chunks fall through to `text_inner` so
        // `updatecursor` and combining-mark merges stay identical to C libvterm.
        if run == 0 || (run < limit && bytes[run] >= 0x80) {
            return None;
        }

        let oldpos = self.pos;
        let mut offset = 0usize;
        let mut last_pos = self.pos;

        while offset < run {
            if self.at_phantom || self.pos.col.wrapping_add(1) > self.this_row_width() {
                self.linefeed(cb);
                self.pos.col = 0;
                self.at_phantom = false;
                let row = self.pos.row;
                if let Some(li) = self.lineinfo_mut(row) {
                    li.continuation = true;
                }
            }

            let row_width = self.this_row_width();
            let avail = usize::try_from(row_width.saturating_sub(self.pos.col).max(1)).unwrap_or(1);
            let chunk_len = (run - offset).min(avail);
            let start_pos = self.pos;
            let li = self.lineinfo_at(start_pos.row);

            cb.putascii_run(
                &bytes[offset..offset + chunk_len],
                self.protected_cell,
                li.doublewidth,
                li.doubleheight,
                start_pos,
            );

            last_pos = Pos {
                row: start_pos.row,
                col: start_pos.col.wrapping_add((chunk_len - 1) as i32),
            };
            let end_col = start_pos.col.wrapping_add(chunk_len as i32);
            if end_col >= row_width {
                self.pos.col = last_pos.col;
                self.at_phantom = true;
            } else {
                self.pos.col = end_col;
            }
            offset += chunk_len;
        }

        let last_byte = bytes[run - 1];
        self.grapheme_buf[0] = last_byte;
        self.grapheme_len = 1;
        self.grapheme_last = u32::from(last_byte);
        self.grapheme_state = 0;
        self.combine_width = 1;
        self.combine_pos = last_pos;

        self.updatecursor(cb, oldpos, false);
        Some(run)
    }

    fn text_inner(
        &mut self,
        bytes: &[u8],
        cp: &mut Vec<u32>,
        cb: &mut impl StateCallbacks,
    ) -> usize {
        let oldpos = self.pos;
        let mut eaten = 0usize;

        // `None` selects the shared UTF-8 decoder.
        let first = bytes.first().copied().unwrap_or(0);
        let mut set = if self.gsingle_set != 0 {
            Some(self.gsingle_set)
        } else if (first & 0x80) == 0 {
            Some(self.gl_set)
        } else if self.utf8 {
            None
        } else {
            Some(self.gr_set)
        };
        if set.is_some_and(|i| self.encoding[i].enc == Encoding::Utf8) {
            // Only use one UTF-8 encoding state.
            set = None;
        }
        let cplen = if self.gsingle_set != 0 { 1 } else { MAX_POINTS };
        let enc = match set {
            Some(i) => &mut self.encoding[i],
            None => &mut self.encoding_utf8,
        };
        enc.decode(cp, cplen, bytes, &mut eaten);

        // An encoding (e.g. UTF-8) may not have enough bytes yet for even a
        // single codepoint.
        let npoints = cp.len();
        if npoints == 0 {
            return eaten;
        }

        if self.gsingle_set != 0 {
            self.gsingle_set = 0;
        }

        let mut i = 0usize;
        let mut grapheme_state: i32 = 0;
        let mut grapheme_len = 0usize;
        let mut recombine = false;

        // See if the cursor has moved since
        if self.pos.row == self.combine_pos.row
            && (self.combine_pos.col..=self.combine_pos.col.wrapping_add(self.combine_width))
                .contains(&self.pos.col)
            && cb.is_composing(self.grapheme_last, cp[0], &mut self.grapheme_state)
        {
            // A combining char that needs to be merged with the previous glyph
            grapheme_len = self.grapheme_len;
            grapheme_state = self.grapheme_state;
            self.pos.col = self.combine_pos.col;
            self.at_phantom = false;
            recombine = true;
        }

        while i < npoints {
            // Try to find combining characters following this
            loop {
                if grapheme_len < MAX_SCHAR_SIZE - 4 {
                    grapheme_len += char2bytes(cp[i], &mut self.grapheme_buf[grapheme_len..]);
                }
                i += 1;
                if !(i < npoints && cb.is_composing(cp[i - 1], cp[i], &mut grapheme_state)) {
                    break;
                }
            }

            let width = cb.cells(&self.grapheme_buf[..grapheme_len]);

            if self.at_phantom || self.pos.col.wrapping_add(width) > self.this_row_width() {
                self.linefeed(cb);
                self.pos.col = 0;
                self.at_phantom = false;
                let row = self.pos.row;
                if let Some(li) = self.lineinfo_mut(row) {
                    li.continuation = true;
                }
            }

            if self.mode.insert && !recombine {
                let rect = Rect {
                    start_row: self.pos.row,
                    end_row: self.pos.row + 1,
                    start_col: self.pos.col,
                    end_col: self.this_row_width(),
                };
                self.scroll(cb, rect, 0, -1);
            }

            self.putglyph(cb, &self.grapheme_buf[..grapheme_len], width, self.pos);

            if i == npoints {
                // End of the buffer. Save the chars in case we have to combine
                // with more on the next call.
                self.grapheme_len = grapheme_len;
                self.grapheme_last = cp[i - 1];
                self.grapheme_state = grapheme_state;
                self.combine_width = width;
                self.combine_pos = self.pos;
            } else {
                grapheme_len = 0;
                recombine = false;
            }

            if self.pos.col.wrapping_add(width) >= self.this_row_width() {
                if self.mode.autowrap {
                    self.at_phantom = true;
                }
            } else {
                self.pos.col = self.pos.col.wrapping_add(width);
            }
        }

        self.updatecursor(cb, oldpos, false);
        eaten
    }

    fn on_control(&mut self, control: u8, cb: &mut impl StateCallbacks) -> bool {
        let oldpos = self.pos;

        match control {
            0x07 => cb.bell(), // BEL - ECMA-48 8.3.3
            0x08 => {
                // BS - ECMA-48 8.3.5
                if self.pos.col > 0 {
                    self.pos.col -= 1;
                }
            }
            0x09 => self.tab(1, 1), // HT - ECMA-48 8.3.60
            0x0a..=0x0c => {
                // LF - ECMA-48 8.3.74, VT, FF
                self.linefeed(cb);
                if self.mode.newline {
                    self.pos.col = 0;
                }
            }
            0x0d => self.pos.col = 0,  // CR - ECMA-48 8.3.15
            0x0e => self.gl_set = 1,   // LS1 - ECMA-48 8.3.76
            0x0f => self.gl_set = 0,   // LS0 - ECMA-48 8.3.75
            0x84 => self.linefeed(cb), // IND - DEPRECATED but implemented for completeness
            0x85 => {
                // NEL - ECMA-48 8.3.86
                self.linefeed(cb);
                self.pos.col = 0;
            }
            0x88 => self.set_col_tabstop(self.pos.col), // HTS - ECMA-48 8.3.62
            0x8d => {
                // RI - ECMA-48 8.3.104
                if self.pos.row == self.scrollregion_top {
                    let rect = Rect {
                        start_row: self.scrollregion_top,
                        end_row: self.region_bottom(),
                        start_col: self.region_left(),
                        end_col: self.region_right(),
                    };
                    self.scroll(cb, rect, -1, 0);
                } else if self.pos.row > 0 {
                    self.pos.row -= 1;
                }
            }
            0x8e => self.gsingle_set = 2, // SS2 - ECMA-48 8.3.141
            0x8f => self.gsingle_set = 3, // SS3 - ECMA-48 8.3.142
            _ => return cb.fallback_control(control),
        }

        self.updatecursor(cb, oldpos, true);
        true
    }

    fn on_escape(&mut self, bytes: &[u8], cb: &mut impl StateCallbacks) {
        let len = bytes.len();
        let Some(&first) = bytes.first() else {
            return;
        };

        // Easier to decode this from the first byte, even though the final
        // byte terminates it.
        match first {
            b' ' => {
                if len != 2 {
                    return;
                }
                match bytes[1] {
                    b'F' => self.ctrl8bit = false, // S7C1T
                    b'G' => self.ctrl8bit = true,  // S8C1T
                    _ => {}
                }
            }
            b'#' => {
                if len != 2 {
                    return;
                }
                let row = self.pos.row;
                match bytes[1] {
                    // DECDHL top
                    b'3' if !self.mode.leftrightmargin => {
                        self.set_lineinfo(cb, row, false, true, 1);
                    }
                    // DECDHL bottom
                    b'4' if !self.mode.leftrightmargin => {
                        self.set_lineinfo(cb, row, false, true, 2);
                    }
                    // DECSWL
                    b'5' if !self.mode.leftrightmargin => {
                        self.set_lineinfo(cb, row, false, false, 0);
                    }
                    // DECDWL
                    b'6' if !self.mode.leftrightmargin => {
                        self.set_lineinfo(cb, row, false, true, 0);
                    }
                    b'8' => {
                        // DECALN
                        let mut pos = Pos::default();
                        while pos.row < self.rows {
                            pos.col = 0;
                            while pos.col < self.row_width(pos.row) {
                                self.putglyph(cb, b"E", 1, pos);
                                pos.col += 1;
                            }
                            pos.row += 1;
                        }
                    }
                    _ => {}
                }
            }
            b'(' | b')' | b'*' | b'+' => {
                // SCS
                if len != 2 {
                    return;
                }
                let setnum = usize::from(first - b'(');
                if let Some(newenc) = lookup_encoding(EncodingType::Single94, bytes[1]) {
                    self.encoding[setnum] = EncodingInstance::new(newenc);
                }
            }
            b'7' => self.savecursor(cb, true),  // DECSC
            b'8' => self.savecursor(cb, false), // DECRC
            b'<' => {} // Ignored by VT100. Used in VT52 mode to switch up to VT100
            b'=' => self.mode.keypad = true, // DECKPAM
            b'>' => self.mode.keypad = false, // DECKPNM
            b'c' => {
                // RIS - ECMA-48 8.3.105
                let oldpos = self.pos;
                self.reset(true, cb);
                cb.movecursor(self.pos, oldpos, self.mode.cursor_visible);
            }
            b'n' => self.gl_set = 2, // LS2 - ECMA-48 8.3.78
            b'o' => self.gl_set = 3, // LS3 - ECMA-48 8.3.80
            b'~' => self.gr_set = 1, // LS1R - ECMA-48 8.3.77
            b'}' => self.gr_set = 2, // LS2R - ECMA-48 8.3.79
            b'|' => self.gr_set = 3, // LS3R - ECMA-48 8.3.81
            _ => {}
        }
    }

    fn set_mode(&mut self, num: i32, val: bool) {
        match num {
            4 => self.mode.insert = val,   // IRM - ECMA-48 7.2.10
            20 => self.mode.newline = val, // LNM - ANSI X3.4-1977
            _ => {}
        }
    }

    fn set_dec_mode(&mut self, cb: &mut impl StateCallbacks, num: i32, val: bool) {
        match num {
            1 => self.mode.cursor = val,
            5 => {
                // DECSCNM - screen mode
                self.settermprop_bool(cb, Prop::Reverse, val);
            }
            6 => {
                // DECOM - origin mode
                let oldpos = self.pos;
                self.mode.origin = val;
                self.pos.row = if val { self.scrollregion_top } else { 0 };
                self.pos.col = if val { self.region_left() } else { 0 };
                self.updatecursor(cb, oldpos, true);
            }
            7 => self.mode.autowrap = val,
            12 => {
                self.settermprop_bool(cb, Prop::CursorBlink, val);
            }
            25 => {
                self.settermprop_bool(cb, Prop::CursorVisible, val);
            }
            69 => {
                // DECVSSM - vertical split screen mode
                // DECLRMM - left/right margin mode
                self.mode.leftrightmargin = val;
                if val {
                    // Setting DECVSSM must clear doublewidth/doubleheight state of every line
                    let mut row = 0;
                    while row < self.rows {
                        self.set_lineinfo(cb, row, true, false, 0);
                        row += 1;
                    }
                }
            }
            1000 | 1002 | 1003 => {
                let v = if !val {
                    PROP_MOUSE_NONE
                } else if num == 1000 {
                    PROP_MOUSE_CLICK
                } else if num == 1002 {
                    PROP_MOUSE_DRAG
                } else {
                    PROP_MOUSE_MOVE
                };
                self.settermprop_int(cb, Prop::Mouse, v);
            }
            1004 => {
                self.settermprop_bool(cb, Prop::FocusReport, val);
                self.mode.report_focus = val;
            }
            1005 => {
                self.mouse_protocol = if val {
                    MouseProtocol::Utf8
                } else {
                    MouseProtocol::X10
                };
            }
            1006 => {
                self.mouse_protocol = if val {
                    MouseProtocol::Sgr
                } else {
                    MouseProtocol::X10
                };
            }
            1015 => {
                self.mouse_protocol = if val {
                    MouseProtocol::Rxvt
                } else {
                    MouseProtocol::X10
                };
            }
            1047 => {
                self.settermprop_bool(cb, Prop::AltScreen, val);
            }
            1048 => self.savecursor(cb, val),
            1049 => {
                self.settermprop_bool(cb, Prop::AltScreen, val);
                self.savecursor(cb, val);
            }
            2004 => self.mode.bracketpaste = val,
            2026 => {
                // Synchronized output
                self.settermprop_bool(cb, Prop::SyncOutput, val);
            }
            2031 => {
                self.settermprop_bool(cb, Prop::ThemeUpdates, val);
            }
            _ => {}
        }
    }

    fn request_dec_mode(&self, cb: &mut impl StateCallbacks, num: i32) {
        let reply = match num {
            1 => self.mode.cursor,
            5 => self.mode.screen,
            6 => self.mode.origin,
            7 => self.mode.autowrap,
            12 => self.mode.cursor_blink,
            25 => self.mode.cursor_visible,
            69 => self.mode.leftrightmargin,
            1000 => self.mouse_flags == MOUSE_WANT_CLICK,
            1002 => self.mouse_flags == (MOUSE_WANT_CLICK | MOUSE_WANT_DRAG),
            1003 => self.mouse_flags == (MOUSE_WANT_CLICK | MOUSE_WANT_MOVE),
            1004 => self.mode.report_focus,
            1005 => self.mouse_protocol == MouseProtocol::Utf8,
            1006 => self.mouse_protocol == MouseProtocol::Sgr,
            1015 => self.mouse_protocol == MouseProtocol::Rxvt,
            1047 => self.mode.alt_screen,
            2004 => self.mode.bracketpaste,
            2026 => self.mode.synchronized_output,
            2031 => self.mode.theme_updates,
            _ => {
                self.push_output_ctrl(cb, C1_CSI, format!("?{num};0$y").as_bytes());
                return;
            }
        };
        let r = if reply { 1 } else { 2 };
        self.push_output_ctrl(cb, C1_CSI, format!("?{num};{r}$y").as_bytes());
    }

    fn request_version_string(&self, cb: &mut impl StateCallbacks) {
        let body = format!(">|libvterm({VTERM_VERSION_MAJOR}.{VTERM_VERSION_MINOR})");
        self.push_output_str(cb, C1_DCS, true, body.as_bytes());
    }

    fn request_key_encoding_flags(&self, cb: &mut impl StateCallbacks) {
        let flags = self.key_encoding_stacks[self.screen_index()].top();

        let mut reply = 0;
        if flags.disambiguate {
            reply |= KEY_ENCODING_DISAMBIGUATE;
        }
        if flags.report_events {
            reply |= KEY_ENCODING_REPORT_EVENTS;
        }
        if flags.report_alternate {
            reply |= KEY_ENCODING_REPORT_ALTERNATE;
        }
        if flags.report_all_keys {
            reply |= KEY_ENCODING_REPORT_ALL_KEYS;
        }
        if flags.report_associated {
            reply |= KEY_ENCODING_REPORT_ASSOCIATED;
        }

        self.push_output_ctrl(cb, C1_CSI, format!("?{reply}u").as_bytes());
    }

    fn set_key_encoding_flags(&mut self, arg: i32, mode: i32) {
        // When mode is 3, bits set in arg reset the corresponding mode
        let set = mode != 3;
        // Every flag starts cleared, so a clear bit leaves its flag off in any mode.
        let pick = |bit: i32| (arg & bit) != 0 && set;

        let flags = KeyEncodingFlags {
            disambiguate: pick(KEY_ENCODING_DISAMBIGUATE),
            report_events: pick(KEY_ENCODING_REPORT_EVENTS),
            report_alternate: pick(KEY_ENCODING_REPORT_ALTERNATE),
            report_all_keys: pick(KEY_ENCODING_REPORT_ALL_KEYS),
            report_associated: pick(KEY_ENCODING_REPORT_ASSOCIATED),
        };

        let screen = self.screen_index();
        let stack = &mut self.key_encoding_stacks[screen];
        let top = usize::from(stack.size.max(1)) - 1;
        if let Some(item) = stack.items.get_mut(top) {
            *item = flags;
        }
    }

    fn push_key_encoding_flags(&mut self, arg: i32) {
        let screen = self.screen_index();
        let stack = &mut self.key_encoding_stacks[screen];
        if usize::from(stack.size) >= stack.items.len() {
            // Evict oldest entry when stack is full
            stack.items.copy_within(1.., 0);
        } else {
            stack.size += 1;
        }
        self.set_key_encoding_flags(arg, 1);
    }

    fn pop_key_encoding_flags(&mut self, arg: i32) {
        let screen = self.screen_index();
        let stack = &mut self.key_encoding_stacks[screen];
        if arg >= i32::from(stack.size) {
            stack.size = 1;
            // If a pop request is received that empties the stack, all flags are reset.
            stack.items[0] = KeyEncodingFlags::default();
        } else if arg > 0 {
            // arg < size here, so it fits in a u8.
            stack.size -= arg as u8;
        }
    }

    fn on_csi(
        &mut self,
        leader: &[u8],
        args: &[i64],
        intermed: &[u8],
        command: u8,
        cb: &mut impl StateCallbacks,
    ) -> bool {
        let leader_byte = match leader {
            [] => 0,
            [b @ (b'?' | b'>' | b'<' | b'=')] => *b,
            _ => return false,
        };
        let intermed_byte = match intermed {
            [] => 0,
            [b @ (b' ' | b'!' | b'"' | b'$' | b'\'')] => *b,
            _ => return false,
        };

        let oldpos = self.pos;
        let mut cancel_phantom = true;
        let a0 = args.first().copied().unwrap_or(CSI_ARG_MISSING);

        match (intermed_byte, leader_byte, command) {
            (0, 0, 0x40) => {
                // ICH - ECMA-48 8.3.64
                let count = csi_arg_count(a0);
                if self.is_cursor_in_scrollregion() {
                    let end_col = if self.mode.leftrightmargin {
                        self.region_right()
                    } else {
                        self.this_row_width()
                    };
                    let rect = Rect {
                        start_row: self.pos.row,
                        end_row: self.pos.row + 1,
                        start_col: self.pos.col,
                        end_col,
                    };
                    self.scroll(cb, rect, 0, -count);
                }
            }
            (0, 0, 0x41) => {
                // CUU - ECMA-48 8.3.22
                self.pos.row = self.pos.row.wrapping_sub(csi_arg_count(a0));
                self.at_phantom = false;
            }
            (0, 0, 0x42) => {
                // CUD - ECMA-48 8.3.19
                self.pos.row = self.pos.row.wrapping_add(csi_arg_count(a0));
                self.at_phantom = false;
            }
            (0, 0, 0x43) => {
                // CUF - ECMA-48 8.3.20
                self.pos.col = self.pos.col.wrapping_add(csi_arg_count(a0));
                self.at_phantom = false;
            }
            (0, 0, 0x44) => {
                // CUB - ECMA-48 8.3.18
                self.pos.col = self.pos.col.wrapping_sub(csi_arg_count(a0));
                self.at_phantom = false;
            }
            (0, 0, 0x45) => {
                // CNL - ECMA-48 8.3.12
                let count = csi_arg_count(a0);
                self.pos.col = 0;
                self.pos.row = self.pos.row.wrapping_add(count);
                self.at_phantom = false;
            }
            (0, 0, 0x46) => {
                // CPL - ECMA-48 8.3.13
                let count = csi_arg_count(a0);
                self.pos.col = 0;
                self.pos.row = self.pos.row.wrapping_sub(count);
                self.at_phantom = false;
            }
            (0, 0, 0x47) => {
                // CHA - ECMA-48 8.3.9
                self.pos.col = csi_arg_or(a0, 1).wrapping_sub(1);
                self.at_phantom = false;
            }
            (0, 0, 0x48) | (0, 0, 0x66) => {
                // CUP - ECMA-48 8.3.21, HVP - ECMA-48 8.3.63
                let row = csi_arg_or(a0, 1);
                let col = csi_arg1_or(args, 1);
                // zero-based
                self.pos.row = row.wrapping_sub(1);
                self.pos.col = col.wrapping_sub(1);
                if self.mode.origin {
                    self.pos.row = self.pos.row.wrapping_add(self.scrollregion_top);
                    self.pos.col = self.pos.col.wrapping_add(self.region_left());
                }
                self.at_phantom = false;
            }
            (0, 0, 0x49) => {
                // CHT - ECMA-48 8.3.10
                self.tab(csi_arg_count(a0), 1);
            }
            (0, 0, 0x4a) | (0, b'?', 0x4a) => {
                // ED - ECMA-48 8.3.39, DECSED - Selective Erase in Display
                let selective = leader_byte == b'?';
                let (row, col) = (self.pos.row, self.pos.col);
                match csi_arg(a0) {
                    CSI_ARG_MISSING | 0 => {
                        let mut rect = Rect {
                            start_row: row,
                            end_row: row + 1,
                            start_col: col,
                            end_col: self.cols,
                        };
                        if rect.end_col > rect.start_col {
                            self.erase(cb, rect, selective);
                        }

                        rect.start_row = row + 1;
                        rect.end_row = self.rows;
                        rect.start_col = 0;
                        for r in rect.start_row..rect.end_row {
                            self.set_lineinfo(cb, r, true, false, 0);
                        }
                        if rect.end_row > rect.start_row {
                            self.erase(cb, rect, selective);
                        }
                    }
                    1 => {
                        let mut rect = Rect {
                            start_row: 0,
                            end_row: row,
                            start_col: 0,
                            end_col: self.cols,
                        };
                        for r in rect.start_row..rect.end_row {
                            self.set_lineinfo(cb, r, true, false, 0);
                        }
                        if rect.end_col > rect.start_col {
                            self.erase(cb, rect, selective);
                        }

                        rect.start_row = row;
                        rect.end_row = row + 1;
                        rect.end_col = col + 1;
                        if rect.end_row > rect.start_row {
                            self.erase(cb, rect, selective);
                        }
                    }
                    2 => {
                        let rect = Rect {
                            start_row: 0,
                            end_row: self.rows,
                            start_col: 0,
                            end_col: self.cols,
                        };
                        for r in rect.start_row..rect.end_row {
                            self.set_lineinfo(cb, r, true, false, 0);
                        }
                        self.erase(cb, rect, selective);
                    }
                    3 if cb.sb_clear() => return true,
                    _ => {}
                }
            }
            (0, 0, 0x4b) | (0, b'?', 0x4b) => {
                // EL - ECMA-48 8.3.41, DECSEL - Selective Erase in Line
                let selective = leader_byte == b'?';
                let (start_col, end_col) = match csi_arg(a0) {
                    CSI_ARG_MISSING | 0 => (self.pos.col, self.this_row_width()),
                    1 => (0, self.pos.col + 1),
                    2 => (0, self.this_row_width()),
                    _ => return false,
                };
                let rect = Rect {
                    start_row: self.pos.row,
                    end_row: self.pos.row + 1,
                    start_col,
                    end_col,
                };
                if rect.end_col > rect.start_col {
                    self.erase(cb, rect, selective);
                }
            }
            (0, 0, 0x4c) | (0, 0, 0x4d) => {
                // IL - ECMA-48 8.3.67, DL - ECMA-48 8.3.32
                let count = csi_arg_count(a0);
                if self.is_cursor_in_scrollregion() {
                    let rect = Rect {
                        start_row: self.pos.row,
                        end_row: self.region_bottom(),
                        start_col: self.region_left(),
                        end_col: self.region_right(),
                    };
                    let downward = if command == 0x4c { -count } else { count };
                    self.scroll(cb, rect, downward, 0);
                }
            }
            (0, 0, 0x50) => {
                // DCH - ECMA-48 8.3.26
                let count = csi_arg_count(a0);
                if self.is_cursor_in_scrollregion() {
                    let end_col = if self.mode.leftrightmargin {
                        self.region_right()
                    } else {
                        self.this_row_width()
                    };
                    let rect = Rect {
                        start_row: self.pos.row,
                        end_row: self.pos.row + 1,
                        start_col: self.pos.col,
                        end_col,
                    };
                    self.scroll(cb, rect, 0, count);
                }
            }
            (0, 0, 0x53) | (0, 0, 0x54) => {
                // SU - ECMA-48 8.3.147, SD - ECMA-48 8.3.113
                let count = csi_arg_count(a0);
                let rect = Rect {
                    start_row: self.scrollregion_top,
                    end_row: self.region_bottom(),
                    start_col: self.region_left(),
                    end_col: self.region_right(),
                };
                let downward = if command == 0x53 { count } else { -count };
                self.scroll(cb, rect, downward, 0);
            }
            (0, 0, 0x58) => {
                // ECH - ECMA-48 8.3.38
                let count = csi_arg_count(a0);
                let mut rect = Rect {
                    start_row: self.pos.row,
                    end_row: self.pos.row + 1,
                    start_col: self.pos.col,
                    end_col: self.pos.col.wrapping_add(count),
                };
                let width = self.this_row_width();
                if rect.end_col > width {
                    rect.end_col = width;
                }
                self.erase(cb, rect, false);
            }
            (0, 0, 0x5a) => {
                // CBT - ECMA-48 8.3.7
                self.tab(csi_arg_count(a0), -1);
            }
            (0, 0, 0x60) => {
                // HPA - ECMA-48 8.3.57
                self.pos.col = csi_arg_or(a0, 1).wrapping_sub(1);
                self.at_phantom = false;
            }
            (0, 0, 0x61) => {
                // HPR - ECMA-48 8.3.59
                self.pos.col = self.pos.col.wrapping_add(csi_arg_count(a0));
                self.at_phantom = false;
            }
            (0, 0, 0x62) => {
                // REP - ECMA-48 8.3.103
                let row_width = self.this_row_width();
                let count = csi_arg_count(a0);
                let mut col = self.pos.col.wrapping_add(count);
                if col > row_width {
                    col = row_width;
                }
                let buf = self.grapheme_buf;
                let glyph = &buf[..self.grapheme_len];
                let width = self.combine_width;
                if width > 0 {
                    while self.pos.col < col {
                        self.putglyph(cb, glyph, width, self.pos);
                        self.pos.col += width;
                    }
                    if self.pos.col.wrapping_add(width) >= row_width && self.mode.autowrap {
                        self.at_phantom = true;
                        cancel_phantom = false;
                    }
                }
            }
            (0, 0, 0x63) => {
                // DA - ECMA-48 8.3.24
                if csi_arg_or(a0, 0) == 0 {
                    // DEC VT100 response
                    let body = format!("?{PRIMARY_DEVICE_ATTR}c");
                    self.push_output_ctrl(cb, C1_CSI, body.as_bytes());
                }
            }
            (0, b'>', 0x63) => {
                // DEC secondary Device Attributes
                self.push_output_ctrl(cb, C1_CSI, b">0;100;0c");
            }
            (0, 0, 0x64) => {
                // VPA - ECMA-48 8.3.158
                self.pos.row = csi_arg_or(a0, 1).wrapping_sub(1);
                if self.mode.origin {
                    self.pos.row = self.pos.row.wrapping_add(self.scrollregion_top);
                }
                self.at_phantom = false;
            }
            (0, 0, 0x65) => {
                // VPR - ECMA-48 8.3.160
                self.pos.row = self.pos.row.wrapping_add(csi_arg_count(a0));
                self.at_phantom = false;
            }
            (0, 0, 0x67) => {
                // TBC - ECMA-48 8.3.154
                match csi_arg_or(a0, 0) {
                    0 => self.clear_col_tabstop(self.pos.col),
                    3 | 5 => {
                        for col in 0..self.cols {
                            self.clear_col_tabstop(col);
                        }
                    }
                    // 1, 2 and 4 aren't meaningful yet without line tab stops
                    1 | 2 | 4 => {}
                    _ => return false,
                }
            }
            (0, 0, 0x68) => {
                // SM - ECMA-48 8.3.125
                if !csi_arg_is_missing(a0) {
                    self.set_mode(csi_int(a0), true);
                }
            }
            (0, b'?', 0x68) => {
                // DEC private mode set
                for &a in args {
                    if !csi_arg_is_missing(a) {
                        self.set_dec_mode(cb, csi_int(a), true);
                    }
                }
            }
            (0, 0, 0x6a) => {
                // HPB - ECMA-48 8.3.58
                self.pos.col = self.pos.col.wrapping_sub(csi_arg_count(a0));
                self.at_phantom = false;
            }
            (0, 0, 0x6b) => {
                // VPB - ECMA-48 8.3.159
                self.pos.row = self.pos.row.wrapping_sub(csi_arg_count(a0));
                self.at_phantom = false;
            }
            (0, 0, 0x6c) => {
                // RM - ECMA-48 8.3.106
                if !csi_arg_is_missing(a0) {
                    self.set_mode(csi_int(a0), false);
                }
            }
            (0, b'?', 0x6c) => {
                // DEC private mode reset
                for &a in args {
                    if !csi_arg_is_missing(a) {
                        self.set_dec_mode(cb, csi_int(a), false);
                    }
                }
            }
            (0, 0, 0x6d) => {
                // SGR - ECMA-48 8.3.117
                self.setpen(args, cb);
            }
            (0, b'?', 0x6d) => {
                // DECSGR: alternative ways to request subscript/superscript/off
                for &a in args {
                    match csi_arg(a) {
                        4 => self.setpen(&[73], cb),  // Superscript on
                        5 => self.setpen(&[74], cb),  // Subscript on
                        24 => self.setpen(&[75], cb), // Super+subscript off
                        _ => {}
                    }
                }
            }
            (0, 0, 0x6e) | (0, b'?', 0x6e) => {
                // DSR - ECMA-48 8.3.35, DECDSR
                let qmark = if leader_byte == b'?' { "?" } else { "" };
                match csi_arg_or(a0, 0) {
                    5 => {
                        let body = format!("{qmark}0n");
                        self.push_output_ctrl(cb, C1_CSI, body.as_bytes());
                    }
                    6 => {
                        // CPR - cursor position report
                        let body = format!("{qmark}{};{}R", self.pos.row + 1, self.pos.col + 1);
                        self.push_output_ctrl(cb, C1_CSI, body.as_bytes());
                    }
                    996 => {
                        if let Some(dark) = cb.theme() {
                            let body = format!("?997;{}n", if dark { '1' } else { '2' });
                            self.push_output_ctrl(cb, C1_CSI, body.as_bytes());
                        }
                    }
                    // 0 to 4 are replies; ignore them.
                    _ => {}
                }
            }
            (b'!', 0, 0x70) => {
                // DECSTR - DEC soft terminal reset
                self.reset(false, cb);
            }
            (b'$', b'?', 0x70) => {
                // DECRQM
                self.request_dec_mode(cb, csi_int(a0));
            }
            (0, b'>', 0x71) => {
                // XTVERSION - xterm query version string
                self.request_version_string(cb);
            }
            (b' ', 0, 0x71) => {
                // DECSCUSR - DEC set cursor shape
                let (blink, shape) = match csi_arg_or(a0, 1) {
                    0 | 1 => (true, CURSORSHAPE_BLOCK),
                    2 => (false, CURSORSHAPE_BLOCK),
                    3 => (true, CURSORSHAPE_UNDERLINE),
                    4 => (false, CURSORSHAPE_UNDERLINE),
                    5 => (true, CURSORSHAPE_BAR_LEFT),
                    6 => (false, CURSORSHAPE_BAR_LEFT),
                    _ => (false, 0),
                };
                if shape != 0 {
                    self.settermprop_bool(cb, Prop::CursorBlink, blink);
                    self.settermprop_int(cb, Prop::CursorShape, shape);
                }
            }
            (b'"', 0, 0x71) => {
                // DECSCA - DEC select character protection attribute
                match csi_arg_or(a0, 0) {
                    0 | 2 => self.protected_cell = false,
                    1 => self.protected_cell = true,
                    _ => {}
                }
            }
            (0, 0, 0x72) => {
                // DECSTBM - DEC custom
                let mut top = csi_arg_or(a0, 1).wrapping_sub(1);
                let mut bottom = csi_arg1_or(args, -1);
                if top < 0 {
                    top = 0;
                }
                if top > self.rows {
                    top = self.rows;
                }
                if bottom < -1 {
                    bottom = -1;
                }
                if top == 0 && bottom == self.rows {
                    bottom = -1;
                } else if bottom > self.rows {
                    bottom = self.rows;
                }
                self.scrollregion_top = top;
                self.scrollregion_bottom = bottom;

                if self.region_bottom() <= self.scrollregion_top {
                    // Invalid
                    self.scrollregion_top = 0;
                    self.scrollregion_bottom = -1;
                }

                // Setting the scrolling region restores the cursor to the home position
                self.home_cursor();
            }
            (0, 0, 0x73) => {
                // DECSLRM - DEC custom
                // Always allow setting these margins, just they won't take effect without DECVSSM
                let mut left = csi_arg_or(a0, 1).wrapping_sub(1);
                let mut right = csi_arg1_or(args, -1);
                if left < 0 {
                    left = 0;
                }
                if left > self.cols {
                    left = self.cols;
                }
                if right < -1 {
                    right = -1;
                }
                if left == 0 && right == self.cols {
                    right = -1;
                } else if right > self.cols {
                    right = self.cols;
                }

                if right > -1 && right <= left {
                    // Invalid
                    left = 0;
                    right = -1;
                }
                self.scrollregion_left = left;
                self.scrollregion_right = right;

                // Setting the scrolling region restores the cursor to the home position
                self.home_cursor();
            }
            (0, b'?', 0x75) => {
                // Kitty query
                self.request_key_encoding_flags(cb);
            }
            (0, b'>', 0x75) => {
                // Kitty push flags
                self.push_key_encoding_flags(csi_arg_or(a0, 0));
            }
            (0, b'<', 0x75) => {
                // Kitty pop flags
                self.pop_key_encoding_flags(csi_arg_or(a0, 1));
            }
            (0, b'=', 0x75) => {
                // Kitty set flags
                let mode = csi_arg1_or(args, 1);
                self.set_key_encoding_flags(csi_arg_or(a0, 0), mode);
            }
            (b'\'', 0, 0x7d) | (b'\'', 0, 0x7e) => {
                // DECIC, DECDC
                let count = csi_arg_count(a0);
                if self.is_cursor_in_scrollregion() {
                    let rect = Rect {
                        start_row: self.scrollregion_top,
                        end_row: self.region_bottom(),
                        start_col: self.pos.col,
                        end_col: self.region_right(),
                    };
                    let rightward = if command == 0x7d { -count } else { count };
                    self.scroll(cb, rect, 0, rightward);
                }
            }
            _ => return cb.fallback_csi(leader, args, intermed, command),
        }

        if self.mode.origin {
            let (top, bottom) = (self.scrollregion_top, self.region_bottom() - 1);
            let (left, right) = (self.region_left(), self.region_right() - 1);
            if self.pos.row < top {
                self.pos.row = top;
            }
            if self.pos.row > bottom {
                self.pos.row = bottom;
            }
            if self.pos.col < left {
                self.pos.col = left;
            }
            if self.pos.col > right {
                self.pos.col = right;
            }
        } else {
            if self.pos.row < 0 {
                self.pos.row = 0;
            }
            if self.pos.row > self.rows - 1 {
                self.pos.row = self.rows - 1;
            }
            if self.pos.col < 0 {
                self.pos.col = 0;
            }
            let right = self.this_row_width() - 1;
            if self.pos.col > right {
                self.pos.col = right;
            }
        }

        self.updatecursor(cb, oldpos, cancel_phantom);
        true
    }

    /// Cursor to the home position after DECSTBM / DECSLRM.
    fn home_cursor(&mut self) {
        self.pos.row = 0;
        self.pos.col = 0;
        if self.mode.origin {
            self.pos.row += self.scrollregion_top;
            self.pos.col += self.region_left();
        }
    }

    fn osc_selection(&mut self, frag: StringFragment<'_>, cb: &mut impl StateCallbacks) {
        let mut s = frag.bytes;
        if frag.initial {
            self.tmp_selection.mask = 0;
            self.tmp_selection.state = SelectionState::Initial;
        }

        while self.tmp_selection.state == SelectionState::Initial && !s.is_empty() {
            // Parse selection parameter
            let sel = &mut self.tmp_selection;
            match s[0] {
                b'c' => sel.mask |= SELECTION_CLIPBOARD,
                b'p' => sel.mask |= SELECTION_PRIMARY,
                b'q' => sel.mask |= SELECTION_SECONDARY,
                b's' => sel.mask |= SELECTION_SELECT,
                c @ b'0'..=b'7' => sel.mask |= SELECTION_CUT0 << (c - b'0'),
                b';' => {
                    sel.state = SelectionState::Selected;
                    if sel.mask == 0 {
                        sel.mask = SELECTION_SELECT | SELECTION_CUT0;
                    }
                }
                _ => {}
            }
            s = &s[1..];
        }

        if s.is_empty() {
            // Clear selection if we're already finished but didn't do anything
            if frag.final_ {
                let empty = StringFragment {
                    bytes: &[],
                    initial: self.tmp_selection.state != SelectionState::Set,
                    final_: true,
                    terminator: Terminator::Bel,
                };
                cb.selection_set(self.tmp_selection.mask, empty);
            }
            return;
        }

        if self.tmp_selection.state == SelectionState::Selected {
            if s[0] == b'?' {
                self.tmp_selection.state = SelectionState::Query;
            } else {
                self.tmp_selection.state = SelectionState::SetInitial;
                self.tmp_selection.recvpartial = 0;
            }
        }

        if self.tmp_selection.state == SelectionState::Query {
            cb.selection_query(self.tmp_selection.mask);
            return;
        }

        if self.tmp_selection.state == SelectionState::Invalid {
            return;
        }

        let Some(mut buffer) = self.selection_buffer.take() else {
            return;
        };
        let buflen = buffer.len();
        let mut bufcur = 0usize;

        let mut x: u32 = 0; // Current decoding value
        let mut n: u32 = 0; // Number of sextets consumed

        if self.tmp_selection.recvpartial != 0 {
            n = self.tmp_selection.recvpartial >> 24;
            // could be up to 18 bits of state in here
            x = self.tmp_selection.recvpartial & 0x03_FFFF;
            self.tmp_selection.recvpartial = 0;
        }

        while buflen - bufcur >= 3 && !s.is_empty() {
            if s[0] == b'=' {
                if n == 2 {
                    buffer[bufcur] = ((x >> 4) & 0xff) as u8;
                    bufcur += 1;
                }
                if n == 3 {
                    buffer[bufcur] = ((x >> 10) & 0xff) as u8;
                    buffer[bufcur + 1] = ((x >> 2) & 0xff) as u8;
                    bufcur += 2;
                }
                while s.first() == Some(&b'=') {
                    s = &s[1..];
                }
                n = 0;
            } else {
                let b = unbase64one(s[0]);
                if b == 0xff {
                    self.tmp_selection.state = SelectionState::Invalid;
                    let empty = StringFragment {
                        bytes: &[],
                        initial: true,
                        final_: true,
                        terminator: Terminator::Bel,
                    };
                    cb.selection_set(self.tmp_selection.mask, empty);
                    break;
                }

                x = (x << 6) | u32::from(b);
                n = n.wrapping_add(1);
                s = &s[1..];

                if n == 4 {
                    buffer[bufcur] = ((x >> 16) & 0xff) as u8;
                    buffer[bufcur + 1] = ((x >> 8) & 0xff) as u8;
                    buffer[bufcur + 2] = (x & 0xff) as u8;
                    bufcur += 3;
                    x = 0;
                    n = 0;
                }
            }

            if s.is_empty() || buflen - bufcur < 3 {
                if bufcur != 0 {
                    let data = StringFragment {
                        bytes: &buffer[..bufcur],
                        initial: self.tmp_selection.state == SelectionState::SetInitial,
                        final_: frag.final_ && s.is_empty(),
                        terminator: Terminator::Bel,
                    };
                    cb.selection_set(self.tmp_selection.mask, data);
                    self.tmp_selection.state = SelectionState::Set;
                }
                bufcur = 0;
            }
        }

        if n != 0 {
            self.tmp_selection.recvpartial = (n << 24) | x;
        }
        self.selection_buffer = Some(buffer);
    }

    fn on_osc(
        &mut self,
        command: i32,
        frag: StringFragment<'_>,
        cb: &mut impl StateCallbacks,
    ) -> bool {
        match command {
            0 => {
                self.settermprop_string(cb, Prop::IconName, frag);
                self.settermprop_string(cb, Prop::Title, frag);
            }
            1 => {
                self.settermprop_string(cb, Prop::IconName, frag);
            }
            2 => {
                self.settermprop_string(cb, Prop::Title, frag);
            }
            52 if self.selection_buffer.is_some() => self.osc_selection(frag, cb),
            _ => {}
        }

        let handled = cb.fallback_osc(command, frag);
        if let Some(uri) = cb.take_pen_uri() {
            self.set_penattr(Attr::Uri, &Value::Int(uri), cb);
        }
        handled
    }

    fn request_status_string(&mut self, frag: StringFragment<'_>, cb: &mut impl StateCallbacks) {
        if frag.initial {
            self.decrqss = [0; 4];
        }

        let cap = self.decrqss.len() - 1;
        let mut i = 0;
        while i < cap && self.decrqss[i] != 0 {
            i += 1;
        }
        let mut s = frag.bytes;
        while i < cap && !s.is_empty() {
            self.decrqss[i] = s[0];
            s = &s[1..];
            i += 1;
        }
        self.decrqss[i] = 0;

        if !frag.final_ {
            return;
        }

        match (self.decrqss[0], self.decrqss[1], self.decrqss[2]) {
            (b'm', 0, 0) => {
                // Query SGR
                let args = self.getpen();
                let mut out: Vec<u8> = if self.ctrl8bit {
                    b"\x901$r".to_vec()
                } else {
                    b"\x1bP1$r".to_vec()
                };
                let argc = args.len();
                for (argi, &a) in args.iter().enumerate() {
                    let sep = if argi == argc - 1 {
                        ""
                    } else if csi_arg_has_more(a) {
                        ":"
                    } else {
                        ";"
                    };
                    out.extend_from_slice(format!("{}{sep}", csi_arg(a)).as_bytes());
                }
                if self.ctrl8bit {
                    out.extend_from_slice(b"m\x9c");
                } else {
                    out.extend_from_slice(b"m\x1b\\");
                }
                if out.len() >= TMPBUFFER_LEN {
                    return;
                }
                cb.output(&out);
            }
            (b'r', 0, 0) => {
                // Query DECSTBM
                let body = format!("1$r{};{}r", self.scrollregion_top + 1, self.region_bottom());
                self.push_output_str(cb, C1_DCS, true, body.as_bytes());
            }
            (b's', 0, 0) => {
                // Query DECSLRM
                let body = format!("1$r{};{}s", self.region_left() + 1, self.region_right());
                self.push_output_str(cb, C1_DCS, true, body.as_bytes());
            }
            (b' ', b'q', 0) => {
                // Query DECSCUSR
                let mut reply = match i32::from(self.mode.cursor_shape) {
                    CURSORSHAPE_BLOCK => 2,
                    CURSORSHAPE_UNDERLINE => 4,
                    CURSORSHAPE_BAR_LEFT => 6,
                    _ => 0,
                };
                if self.mode.cursor_blink {
                    reply -= 1;
                }
                let body = format!("1$r{reply} q");
                self.push_output_str(cb, C1_DCS, true, body.as_bytes());
            }
            (b'"', b'q', 0) => {
                // Query DECSCA
                let body = format!("1$r{}\"q", if self.protected_cell { 1 } else { 2 });
                self.push_output_str(cb, C1_DCS, true, body.as_bytes());
            }
            _ => self.push_output_str(cb, C1_DCS, true, b"0$r"),
        }
    }

    fn on_dcs(
        &mut self,
        command: &[u8],
        frag: StringFragment<'_>,
        cb: &mut impl StateCallbacks,
    ) -> bool {
        if command == b"$q" {
            self.request_status_string(frag, cb);
            return true;
        }
        cb.fallback_dcs(command, frag)
    }

    fn on_resize(&mut self, rows: i32, cols: i32, cb: &mut impl StateCallbacks) {
        let oldpos = self.pos;

        if cols != self.cols {
            let mut newtabstops = vec![0u8; usize_of(cols).div_ceil(8)];
            let mut col = 0;
            while col < self.cols && col < cols {
                let mask = 1u8 << (col & 7);
                let byte = usize_of(col >> 3);
                if self.is_col_tabstop(col) {
                    newtabstops[byte] |= mask;
                } else {
                    newtabstops[byte] &= !mask;
                }
                col += 1;
            }
            while col < cols {
                let mask = 1u8 << (col & 7);
                let byte = usize_of(col >> 3);
                if col % 8 == 0 {
                    newtabstops[byte] |= mask;
                } else {
                    newtabstops[byte] &= !mask;
                }
                col += 1;
            }
            self.tabstops = newtabstops;
        }

        self.rows = rows;
        self.cols = cols;

        if self.scrollregion_bottom > -1 && self.scrollregion_bottom > rows {
            self.scrollregion_bottom = rows;
        }
        if self.scrollregion_right > -1 && self.scrollregion_right > cols {
            self.scrollregion_right = cols;
        }

        let mut fields = StateFields {
            pos: self.pos,
            lineinfos: std::mem::take(&mut self.lineinfos),
        };
        if cb.resize(rows, cols, &mut fields) {
            self.pos = fields.pos;
            self.lineinfos = fields.lineinfos;
        } else {
            // Size the line info to the new row count.
            self.lineinfos = fields.lineinfos;
            let want = usize_of(rows);
            for lines in &mut self.lineinfos {
                if lines.len() < want {
                    lines.resize(want, LineInfo::default());
                }
            }
        }

        self.lineinfo = self.screen_index();

        if self.at_phantom && self.pos.col < cols - 1 {
            self.at_phantom = false;
            self.pos.col += 1;
        }

        if self.pos.row < 0 {
            self.pos.row = 0;
        }
        if self.pos.row >= rows {
            self.pos.row = rows - 1;
        }
        if self.pos.col < 0 {
            self.pos.col = 0;
        }
        if self.pos.col >= cols {
            self.pos.col = cols - 1;
        }

        self.updatecursor(cb, oldpos, true);
    }

    // ---- public state API ----------------------------------------------

    /// `vterm_state_reset`.
    pub fn reset(&mut self, hard: bool, cb: &mut impl StateCallbacks) {
        self.scrollregion_top = 0;
        self.scrollregion_bottom = -1;
        self.scrollregion_left = 0;
        self.scrollregion_right = -1;

        self.mode.keypad = false;
        self.mode.cursor = false;
        self.mode.autowrap = true;
        self.mode.insert = false;
        self.mode.newline = false;
        self.mode.alt_screen = false;
        self.mode.origin = false;
        self.mode.leftrightmargin = false;
        self.mode.bracketpaste = false;
        self.mode.report_focus = false;

        self.mouse_flags = 0;

        self.ctrl8bit = false;

        for col in 0..self.cols {
            if col % 8 == 0 {
                self.set_col_tabstop(col);
            } else {
                self.clear_col_tabstop(col);
            }
        }

        for row in 0..self.rows {
            self.set_lineinfo(cb, row, true, false, 0);
        }

        cb.initpen();

        self.resetpen(cb);

        let default_enc = if self.utf8 {
            lookup_encoding(EncodingType::Utf8, b'u')
        } else {
            lookup_encoding(EncodingType::Single94, b'B')
        };
        if let Some(enc) = default_enc {
            self.encoding = [EncodingInstance::new(enc); 4];
        }

        self.gl_set = 0;
        self.gr_set = 1;
        self.gsingle_set = 0;

        self.protected_cell = false;

        // Initialise the props
        self.settermprop_bool(cb, Prop::CursorVisible, true);
        self.settermprop_bool(cb, Prop::CursorBlink, true);
        self.settermprop_int(cb, Prop::CursorShape, CURSORSHAPE_BLOCK);

        if hard {
            self.pos = Pos::default();
            self.at_phantom = false;

            let rect = Rect {
                start_row: 0,
                end_row: self.rows,
                start_col: 0,
                end_col: self.cols,
            };
            self.erase(cb, rect, false);
        }
    }

    /// `vterm_state_set_termprop`. The value is stored only when the
    /// `settermprop` callback accepts it.
    pub fn set_termprop(
        &mut self,
        prop: Prop,
        val: &PropValue<'_>,
        cb: &mut impl StateCallbacks,
    ) -> bool {
        if !cb.settermprop(prop, val) {
            return false;
        }

        let n = val.int();
        let bit = (n & 1) != 0;
        match prop {
            // we don't store these, just transparently pass through
            Prop::Title | Prop::IconName => {}
            Prop::CursorVisible => self.mode.cursor_visible = bit,
            Prop::CursorBlink => self.mode.cursor_blink = bit,
            Prop::CursorShape => self.mode.cursor_shape = (n & 3) as u8,
            Prop::Reverse => self.mode.screen = bit,
            Prop::AltScreen => {
                self.mode.alt_screen = bit;
                self.lineinfo = self.screen_index();
                if self.mode.alt_screen {
                    let rect = Rect {
                        start_row: 0,
                        end_row: self.rows,
                        start_col: 0,
                        end_col: self.cols,
                    };
                    self.erase(cb, rect, false);
                }
            }
            Prop::Mouse => {
                self.mouse_flags = 0;
                if n != 0 {
                    self.mouse_flags |= MOUSE_WANT_CLICK;
                }
                if n == PROP_MOUSE_DRAG {
                    self.mouse_flags |= MOUSE_WANT_DRAG;
                }
                if n == PROP_MOUSE_MOVE {
                    self.mouse_flags |= MOUSE_WANT_MOVE;
                }
            }
            Prop::FocusReport => self.mode.report_focus = bit,
            Prop::ThemeUpdates => self.mode.theme_updates = bit,
            Prop::SyncOutput => self.mode.synchronized_output = bit,
        }
        true
    }

    /// `vterm_state_focus_in`.
    pub fn focus_in(&self, cb: &mut impl StateCallbacks) {
        if self.mode.report_focus {
            self.push_output_ctrl(cb, C1_CSI, b"I");
        }
    }

    /// `vterm_state_focus_out`.
    pub fn focus_out(&self, cb: &mut impl StateCallbacks) {
        if self.mode.report_focus {
            self.push_output_ctrl(cb, C1_CSI, b"O");
        }
    }
}

/// `memmove` of `height` line infos from row `src` to row `dst`. Ranges that
/// fall outside the buffer are skipped.
fn move_lines(lines: &mut [LineInfo], src: i32, dst: i32, height: i32) {
    let (Ok(src), Ok(dst), Ok(height)) = (
        usize::try_from(src),
        usize::try_from(dst),
        usize::try_from(height),
    ) else {
        return;
    };
    if src + height <= lines.len() && dst + height <= lines.len() {
        lines.copy_within(src..src + height, dst);
    }
}

/// Resets the line infos of rows `start..end`.
fn clear_lines(lines: &mut [LineInfo], start: i32, end: i32) {
    for row in start..end {
        if let Some(li) = usize::try_from(row).ok().and_then(|r| lines.get_mut(r)) {
            *li = LineInfo::default();
        }
    }
}

/// What `vterm_scroll_rect` does: erase the whole area, or move `src` to
/// `dest` and erase what scrolled in.
#[derive(Clone, Copy, Debug)]
pub enum ScrollParts {
    EraseAll(Rect),
    Move { dest: Rect, src: Rect, erase: Rect },
}

/// `vterm_scroll_rect`, as the callbacks it would make.
pub fn scroll_parts(rect: Rect, downward: i32, rightward: i32) -> ScrollParts {
    if downward.wrapping_abs() >= rect.end_row.wrapping_sub(rect.start_row)
        || rightward.wrapping_abs() >= rect.end_col.wrapping_sub(rect.start_col)
    {
        // Scroll more than area; just erase the lot
        return ScrollParts::EraseAll(rect);
    }

    let mut src = Rect::default();
    let mut dest = Rect::default();

    if rightward >= 0 {
        // rect: [XXX................]
        // src:     [----------------]
        // dest: [----------------]
        dest.start_col = rect.start_col;
        dest.end_col = rect.end_col - rightward;
        src.start_col = rect.start_col + rightward;
        src.end_col = rect.end_col;
    } else {
        // rect: [................XXX]
        // src:  [----------------]
        // dest:    [----------------]
        let leftward = -rightward;
        dest.start_col = rect.start_col + leftward;
        dest.end_col = rect.end_col;
        src.start_col = rect.start_col;
        src.end_col = rect.end_col - leftward;
    }

    if downward >= 0 {
        dest.start_row = rect.start_row;
        dest.end_row = rect.end_row - downward;
        src.start_row = rect.start_row + downward;
        src.end_row = rect.end_row;
    } else {
        let upward = -downward;
        dest.start_row = rect.start_row + upward;
        dest.end_row = rect.end_row;
        src.start_row = rect.start_row;
        src.end_row = rect.end_row - upward;
    }

    let mut rect = rect;
    if downward > 0 {
        rect.start_row = rect.end_row - downward;
    } else if downward < 0 {
        rect.end_row = rect.start_row - downward;
    }

    if rightward > 0 {
        rect.start_col = rect.end_col - rightward;
    } else if rightward < 0 {
        rect.end_col = rect.start_col - rightward;
    }

    ScrollParts::Move {
        dest,
        src,
        erase: rect,
    }
}
