//! Window configuration parsing and layout ownership stay in one Rust boundary.
#![allow(clippy::too_many_arguments)]
use super::{extmark, helpers};
pub use crate::value::abi_types::{Config, LinePosition};
use crate::{
    allocation::{self, Arena},
    compositor,
    decoration::{
        ApiArray as Array, ApiData, ApiError as Error, ApiObject as Object, ApiString as String,
        NativeVec, VirtChunk,
    },
    grid::controller::GridCtl,
    value::window::{self},
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr, slice,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Options {
    pub present: u64,
    pub external: bool,
    pub fixed: bool,
    pub focusable: bool,
    pub footer: Object,
    pub footer_pos: String,
    pub hide: bool,
    pub height: i64,
    pub mouse: bool,
    pub relative: String,
    pub row: f64,
    pub style: String,
    pub noautocmd: bool,
    pub vertical: bool,
    pub win: i32,
    pub width: i64,
    pub zindex: i64,
    pub anchor: String,
    pub border: Object,
    pub bufpos: Array,
    pub col: f64,
    pub split: String,
    pub title: Object,
    pub title_pos: String,
    pub cmdline_offset: i64,
}

const fn empty_object() -> Object {
    Object {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}

const fn empty_string() -> String {
    String {
        data: ptr::null_mut(),
        size: 0,
    }
}

const fn empty_array() -> Array {
    Array {
        items: ptr::null_mut(),
        size: 0,
        capacity: 0,
    }
}

const fn string_object(string: String) -> Object {
    Object {
        kind: 4,
        data: ApiData { string },
    }
}

const fn array_object(array: Array) -> Object {
    Object {
        kind: 5,
        data: ApiData { array },
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            present: 0,
            external: false,
            fixed: false,
            focusable: false,
            footer: empty_object(),
            footer_pos: empty_string(),
            hide: false,
            height: 0,
            mouse: false,
            relative: empty_string(),
            row: 0.0,
            style: empty_string(),
            noautocmd: false,
            vertical: false,
            win: 0,
            width: 0,
            zindex: 0,
            anchor: empty_string(),
            border: empty_object(),
            bufpos: empty_array(),
            col: 0.0,
            split: empty_string(),
            title: empty_object(),
            title_pos: empty_string(),
            cmdline_offset: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OptionKey {
    External,
    Fixed,
    Focusable,
    Footer,
    FooterPos,
    Hide,
    Height,
    Mouse,
    Relative,
    Row,
    Style,
    Noautocmd,
    Vertical,
    Win,
    Width,
    Zindex,
    Anchor,
    Border,
    Bufpos,
    Col,
    Split,
    Title,
    TitlePos,
    CmdlineOffset,
}

impl OptionKey {
    const fn bit(self) -> u64 {
        use super::keydict_masks::win_config as masks;
        match self {
            Self::External => masks::BIT_EXTERNAL,
            Self::Fixed => masks::BIT_FIXED,
            Self::Focusable => masks::BIT_FOCUSABLE,
            Self::Footer => masks::BIT_FOOTER,
            Self::FooterPos => masks::BIT_FOOTER_POS,
            Self::Hide => masks::BIT_HIDE,
            Self::Height => masks::BIT_HEIGHT,
            Self::Mouse => masks::BIT_MOUSE,
            Self::Relative => masks::BIT_RELATIVE,
            Self::Row => masks::BIT_ROW,
            Self::Style => masks::BIT_STYLE,
            Self::Noautocmd => masks::BIT_NOAUTOCMD,
            Self::Vertical => masks::BIT_VERTICAL,
            Self::Win => masks::BIT_WIN,
            Self::Width => masks::BIT_WIDTH,
            Self::Zindex => masks::BIT_ZINDEX,
            Self::Anchor => masks::BIT_ANCHOR,
            Self::Border => masks::BIT_BORDER,
            Self::Bufpos => masks::BIT_BUFPOS,
            Self::Col => masks::BIT_COL,
            Self::Split => masks::BIT_SPLIT,
            Self::Title => masks::BIT_TITLE,
            Self::TitlePos => masks::BIT_TITLE_POS,
            Self::CmdlineOffset => masks::BIT__CMDLINE_OFFSET,
        }
    }
}

impl Options {
    #[inline]
    const fn has(&self, key: OptionKey) -> bool {
        self.present & key.bit() != 0
    }

    #[inline]
    fn mark(&mut self, key: OptionKey) {
        self.present |= key.bit();
    }

    #[inline]
    fn mark_all(&mut self, keys: &[OptionKey]) {
        for &key in keys {
            self.mark(key);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum FloatAnchor {
    Nw = 0,
    Ne = 1,
    Sw = 2,
    Se = 3,
}

impl FloatAnchor {
    fn from_bytes(value: &[u8]) -> Option<Self> {
        if value.eq_ignore_ascii_case(b"NW") {
            Some(Self::Nw)
        } else if value.eq_ignore_ascii_case(b"NE") {
            Some(Self::Ne)
        } else if value.eq_ignore_ascii_case(b"SW") {
            Some(Self::Sw)
        } else if value.eq_ignore_ascii_case(b"SE") {
            Some(Self::Se)
        } else {
            None
        }
    }

    const fn from_raw(raw: i32) -> Self {
        match raw {
            1 => Self::Ne,
            2 => Self::Sw,
            3 => Self::Se,
            _ => Self::Nw,
        }
    }

    const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Nw => c"NW",
            Self::Ne => c"NE",
            Self::Sw => c"SW",
            Self::Se => c"SE",
        }
    }

    const fn default_bufpos_row(self) -> f64 {
        match self {
            Self::Sw | Self::Se => 0.0,
            Self::Nw | Self::Ne => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum FloatRelative {
    Editor = 0,
    Win = 1,
    Cursor = 2,
    Mouse = 3,
    Tabline = 4,
    Laststatus = 5,
}

impl FloatRelative {
    fn from_bytes(value: &[u8]) -> Option<Self> {
        if value.eq_ignore_ascii_case(b"editor") {
            Some(Self::Editor)
        } else if value.eq_ignore_ascii_case(b"win") {
            Some(Self::Win)
        } else if value.eq_ignore_ascii_case(b"cursor") {
            Some(Self::Cursor)
        } else if value.eq_ignore_ascii_case(b"mouse") {
            Some(Self::Mouse)
        } else if value.eq_ignore_ascii_case(b"tabline") {
            Some(Self::Tabline)
        } else if value.eq_ignore_ascii_case(b"laststatus") {
            Some(Self::Laststatus)
        } else {
            None
        }
    }

    const fn from_raw(raw: i32) -> Self {
        match raw {
            1 => Self::Win,
            2 => Self::Cursor,
            3 => Self::Mouse,
            4 => Self::Tabline,
            5 => Self::Laststatus,
            _ => Self::Editor,
        }
    }

    const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Editor => c"editor",
            Self::Win => c"win",
            Self::Cursor => c"cursor",
            Self::Mouse => c"mouse",
            Self::Tabline => c"tabline",
            Self::Laststatus => c"laststatus",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum SplitDir {
    Left = 0,
    Right = 1,
    Above = 2,
    Below = 3,
}

impl SplitDir {
    fn from_bytes(value: &[u8]) -> Option<Self> {
        if value.eq_ignore_ascii_case(b"left") {
            Some(Self::Left)
        } else if value.eq_ignore_ascii_case(b"right") {
            Some(Self::Right)
        } else if value.eq_ignore_ascii_case(b"above") {
            Some(Self::Above)
        } else if value.eq_ignore_ascii_case(b"below") {
            Some(Self::Below)
        } else {
            None
        }
    }

    const fn from_raw(raw: i32) -> Self {
        match raw {
            1 => Self::Right,
            2 => Self::Above,
            3 => Self::Below,
            _ => Self::Left,
        }
    }

    const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Left => c"left",
            Self::Right => c"right",
            Self::Above => c"above",
            Self::Below => c"below",
        }
    }

    const fn split_flags(self, toplevel: bool) -> i32 {
        const WSP_VERT: i32 = 2;
        const WSP_HOR: i32 = 4;
        const WSP_TOP: i32 = 8;
        const WSP_BOT: i32 = 16;
        const WSP_BELOW: i32 = 64;
        const WSP_ABOVE: i32 = 128;
        let orient = match self {
            Self::Above | Self::Below => WSP_HOR,
            Self::Left | Self::Right => WSP_VERT,
        };
        let pos = match (toplevel, self) {
            (true, Self::Above | Self::Left) => WSP_TOP,
            (true, Self::Below | Self::Right) => WSP_BOT,
            (false, Self::Above | Self::Left) => WSP_ABOVE,
            (false, Self::Below | Self::Right) => WSP_BELOW,
        };
        orient | pos
    }

    const fn resolve_vertical(
        vertical: bool,
        old: Option<Self>,
        split_right: bool,
        split_below: bool,
    ) -> Self {
        if vertical {
            if matches!(old, Some(Self::Right)) || split_right {
                Self::Right
            } else {
                Self::Left
            }
        } else if matches!(old, Some(Self::Below)) || split_below {
            Self::Below
        } else {
            Self::Above
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum WinStyle {
    Default = 0,
    Minimal = 1,
}

impl WinStyle {
    fn from_bytes(value: &[u8]) -> Option<Self> {
        if value.is_empty() {
            Some(Self::Default)
        } else if value.eq_ignore_ascii_case(b"minimal") {
            Some(Self::Minimal)
        } else {
            None
        }
    }

    const fn from_raw(raw: i32) -> Self {
        match raw {
            1 => Self::Minimal,
            _ => Self::Default,
        }
    }

    const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Default => c"",
            Self::Minimal => c"minimal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BorderTextKind {
    Title,
    Footer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum BorderTextAlign {
    Left = 0,
    Center = 1,
    Right = 2,
}

impl BorderTextAlign {
    fn from_bytes(value: &[u8]) -> Option<Self> {
        match value {
            b"left" => Some(Self::Left),
            b"center" => Some(Self::Center),
            b"right" => Some(Self::Right),
            _ => None,
        }
    }

    const fn from_raw(raw: i32) -> Self {
        match raw {
            1 => Self::Center,
            2 => Self::Right,
            _ => Self::Left,
        }
    }

    const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Left => c"left",
            Self::Center => c"center",
            Self::Right => c"right",
        }
    }
}

const fn empty_config() -> Config {
    Config {
        window: 0,
        bufpos: LinePosition { line: 0, col: 0 },
        height: 0,
        width: 0,
        row: 0.0,
        col: 0.0,
        anchor: 0,
        relative: 0,
        external: false,
        focusable: false,
        mouse: false,
        split: 0,
        zindex: 0,
        style: 0,
        border: false,
        shadow: false,
        border_chars: [[0u8; 32]; 8],
        border_hl_ids: [0i32; 8],
        border_attr: [0i32; 8],
        title: false,
        title_pos: 0,
        title_chunks: NativeVec {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        },
        title_width: 0,
        footer: false,
        footer_pos: 0,
        footer_chunks: NativeVec {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        },
        footer_width: 0,
        noautocmd: false,
        fixed: false,
        hide: false,
        cmdline_offset: 0,
    }
}

/// Unwind-safe RAII guard for `reovim_window_block(true)` / `reovim_window_block(false)`.
struct WindowBlockGuard {
    active: bool,
}

impl Drop for WindowBlockGuard {
    fn drop(&mut self) {
        if self.active {
            crate::value::window::eval_retired::reovim_window_block(false);
        }
    }
}

#[inline]
fn native_tab_arg(tp: *mut c_void, current_tab: *mut c_void) -> *mut c_void {
    if tp == current_tab {
        ptr::null_mut()
    } else {
        tp
    }
}

use super::helpers::set_error as fail;
use reovim_state::typed_refs::{
    FieldOffset, LiveBuffer, LiveTabpage, LiveTabpageMut, LiveWindow, TabpageRef, WindowRef,
    WindowTag, buf, tab, win,
};

const WIN_CONFIG: FieldOffset<WindowTag, Config> = FieldOffset::new(win::CONFIG.offset());

enum ApiValue {
    Integer(i64),
    String(String),
    Array(Array),
    Other,
}

fn decode_object(obj: Object) -> ApiValue {
    // SAFETY: `obj.kind` selects the active field of the `#[repr(C)]` `ApiData` union.
    unsafe {
        match obj.kind {
            2 => ApiValue::Integer(obj.data.integer),
            4 => ApiValue::String(obj.data.string),
            5 => ApiValue::Array(obj.data.array),
            _ => ApiValue::Other,
        }
    }
}

fn cstr_bytes_inner<'a>(p: *const u8, max_len: Option<usize>) -> &'a [u8] {
    if p.is_null() {
        return &[];
    }
    // SAFETY: Caller supplies null or a valid NUL-terminated string pointer (and for `Some(n)`,
    // at least `n` readable bytes at `p`).
    unsafe {
        match max_len {
            Some(n) => helpers::truncate_at_nul(slice::from_raw_parts(p, n)),
            None => helpers::bytes(p),
        }
    }
}

fn cstr_bytes<'a>(p: *const u8) -> &'a [u8] {
    cstr_bytes_inner(p, None)
}

fn api_str_bytes<'a>(s: &String) -> &'a [u8] {
    if s.size == 0 || s.data.is_null() {
        &[]
    } else {
        cstr_bytes_inner(s.data, Some(s.size))
    }
}

fn api_array_slice<'a>(arr: &Array) -> &'a [Object] {
    if arr.size == 0 || arr.items.is_null() {
        return &[];
    }
    // SAFETY: Non-empty `Array` holds `arr.size` initialized `Object`s at `arr.items`.
    unsafe { slice::from_raw_parts(arr.items, arr.size) }
}

fn borrowed_cstrn(bytes: &[u8]) -> String {
    let size = helpers::truncate_at_nul(bytes).len();
    String {
        data: bytes.as_ptr().cast_mut(),
        size,
    }
}

fn window_border_bytes<'a>() -> &'a [u8] {
    // SAFETY: `options::host::window_border()` points to the global `'winborder'` option slot.
    let ptr = unsafe { *crate::options::host::window_border() };
    cstr_bytes(ptr)
}

fn clear_float_config_fields(cfg: &mut Config) {
    let style = cfg.style;
    let cmdline_offset = cfg.cmdline_offset;
    *cfg = Config::default();
    cfg.style = style;
    cfg.cmdline_offset = cmdline_offset;
}

fn invalid(e: &mut Error, name: &CStr, value: &[u8]) {
    helpers::invalid_cstr(e, name, Some(value), 0, true);
}
fn expect_bytes(e: &mut Error, name: &CStr, want: &CStr, actual: Option<&[u8]>) {
    helpers::expect_cstr_bytes(e, name, want.to_bytes(), actual);
}
fn object_type_name(kind: i32) -> &'static [u8] {
    helpers::ApiObjectKind::from_raw(kind)
        .unwrap_or_else(|| std::process::abort())
        .type_name()
        .to_bytes()
}
const fn cstr_api_string(s: &'static CStr) -> String {
    String {
        data: s.as_ptr().cast_mut().cast(),
        size: s.to_bytes().len(),
    }
}
fn required(e: &mut Error, name: &CStr) {
    helpers::set_required(e, name);
}
fn conflict(e: &mut Error, name: &CStr, other: &CStr) {
    helpers::set_conflict(e, name, other);
}
fn defaults() -> Config {
    Config::default()
}
fn cells(s: &String, bounded: bool) -> i32 {
    if s.data.is_null() || (bounded && s.size == 0) {
        return 0;
    }
    // SAFETY: Caller supplies a valid `ApiString` (`s.data` non-null) for display-width calculation.
    unsafe {
        let g = &GridCtl;
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            s.data,
            if bounded { s.size } else { 0 },
            bounded,
            &widths,
            crate::options::host::unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *g.arabic() != 0 && *g.bidi() == 0,
        ) as i32
    }
}
fn parse_anchor(value: &[u8]) -> Option<i32> {
    FloatAnchor::from_bytes(value).map(|a| a as i32)
}
fn parse_relative(value: &[u8]) -> Option<i32> {
    FloatRelative::from_bytes(value).map(|r| r as i32)
}
fn parse_split(value: &[u8]) -> Option<i32> {
    SplitDir::from_bytes(value).map(|d| d as i32)
}
fn parse_bordertext_align(value: &[u8]) -> Option<i32> {
    BorderTextAlign::from_bytes(value).map(|a| a as i32)
}
fn expand_border_pattern(chars: &mut [[u8; 32]; 8], hl_ids: &mut [i32; 8], mut n: usize) {
    while n < 8 {
        chars.copy_within(0..n, n);
        hl_ids.copy_within(0..n, n);
        n *= 2;
    }
}
fn border_has_missing_corner(border_chars: &[[u8; 32]; 8]) -> bool {
    (border_chars[7][0] != 0 && border_chars[1][0] != 0 && border_chars[0][0] == 0)
        || (border_chars[1][0] != 0 && border_chars[3][0] != 0 && border_chars[2][0] == 0)
        || (border_chars[3][0] != 0 && border_chars[5][0] != 0 && border_chars[4][0] == 0)
        || (border_chars[5][0] != 0 && border_chars[7][0] != 0 && border_chars[6][0] == 0)
}
fn border_preset_chars(name: &[u8]) -> Option<[&'static [u8]; 8]> {
    const STYLES: [(&[u8], [&[u8]; 8]); 6] = [
        (
            b"double",
            [
                "╔".as_bytes(),
                "═".as_bytes(),
                "╗".as_bytes(),
                "║".as_bytes(),
                "╝".as_bytes(),
                "═".as_bytes(),
                "╚".as_bytes(),
                "║".as_bytes(),
            ],
        ),
        (
            b"single",
            [
                "┌".as_bytes(),
                "─".as_bytes(),
                "┐".as_bytes(),
                "│".as_bytes(),
                "┘".as_bytes(),
                "─".as_bytes(),
                "└".as_bytes(),
                "│".as_bytes(),
            ],
        ),
        (b"shadow", [b"", b"", b" ", b" ", b" ", b" ", b" ", b""]),
        (
            b"rounded",
            [
                "╭".as_bytes(),
                "─".as_bytes(),
                "╮".as_bytes(),
                "│".as_bytes(),
                "╯".as_bytes(),
                "─".as_bytes(),
                "╰".as_bytes(),
                "│".as_bytes(),
            ],
        ),
        (b"solid", [b" "; 8]),
        (
            b"bold",
            [
                "┏".as_bytes(),
                "━".as_bytes(),
                "┓".as_bytes(),
                "┃".as_bytes(),
                "┛".as_bytes(),
                "━".as_bytes(),
                "┗".as_bytes(),
                "┃".as_bytes(),
            ],
        ),
    ];
    STYLES
        .iter()
        .find(|(preset, _)| *preset == name)
        .map(|(_, chars)| *chars)
}
fn parse_bufpos_items(items: &[Object]) -> Option<LinePosition> {
    let [first, second] = items else {
        return None;
    };
    let (ApiValue::Integer(line), ApiValue::Integer(col)) =
        (decode_object(*first), decode_object(*second))
    else {
        return None;
    };
    Some(LinePosition {
        line: line as i32,
        col: col as i32,
    })
}
fn alloc_single_virt_chunk(text: &[u8]) -> NativeVec<VirtChunk> {
    // SAFETY: `text` is a valid slice; `reovim_xmalloc` and `reovim_xmemdupz` allocate a
    // `VirtChunk` array of length 1 and a NUL-terminated text copy owned by `NativeVec`.
    unsafe {
        let items = allocation::reovim_xmalloc(mem::size_of::<VirtChunk>()).cast::<VirtChunk>();
        let copy = allocation::reovim_xmemdupz(text.as_ptr().cast(), text.len()).cast::<u8>();
        items.write(VirtChunk {
            text: copy,
            highlight: -1,
        });
        NativeVec {
            size: 1,
            capacity: 1,
            items,
        }
    }
}
fn parse_bordertext(text: Object, kind: BorderTextKind, c: &mut Config, e: &mut Error) {
    let (present, chunks, width) = match kind {
        BorderTextKind::Title => (&mut c.title, &mut c.title_chunks, &mut c.title_width),
        BorderTextKind::Footer => (&mut c.footer, &mut c.footer_chunks, &mut c.footer_width),
    };
    match decode_object(text) {
        ApiValue::Array(arr) => {
            if arr.size == 0 {
                expect_bytes(e, c"title/footer", c"non-empty Array", None);
                return;
            }
            *width = 0;
            *chunks = extmark::parse_text(arr, e, Some(width));
            *present = true;
        }
        ApiValue::String(s) => {
            if s.size == 0 {
                *present = false;
                return;
            }
            *chunks = alloc_single_virt_chunk(api_str_bytes(&s));
            *width = cells(&s, false);
            *present = true;
        }
        ApiValue::Integer(_) | ApiValue::Other => {
            expect_bytes(
                e,
                c"title/footer",
                c"String or Array",
                Some(object_type_name(text.kind)),
            );
        }
    }
}
fn resolve_bordertext_pos(is_new_window: bool, value: &[u8]) -> Result<Option<i32>, ()> {
    if value.is_empty() {
        return Ok(is_new_window.then_some(0));
    }
    parse_bordertext_align(value).map(Some).ok_or(())
}
fn apply_border_preset(text: &[u8], c: &mut Config, e: &mut Error) {
    if text.is_empty() || text == b"none" {
        c.border = false;
        c.title = false;
        c.footer = false;
        return;
    }
    let Some(chars) = border_preset_chars(text) else {
        invalid(e, c"border", text);
        return;
    };
    for (dst, ch) in c.border_chars.iter_mut().zip(chars.iter()) {
        *dst = [0; 32];
        dst[..ch.len()].copy_from_slice(ch);
    }
    c.border_hl_ids = [0; 8];
    if text == b"shadow" {
        let mut hl_err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let blend = helpers::hl_id(
            string_object(cstr_api_string(c"FloatShadow")),
            b"shadow",
            &mut hl_err,
        );
        let through = helpers::hl_id(
            string_object(cstr_api_string(c"FloatShadowThrough")),
            b"shadow",
            &mut hl_err,
        );
        helpers::clear_error_ref(&mut hl_err);
        for (i, id) in [
            (2, through),
            (3, blend),
            (4, blend),
            (5, blend),
            (6, through),
        ] {
            c.border_hl_ids[i] = id;
        }
    }
}
fn set_border_cell(
    c: &mut Config,
    idx: usize,
    s: &String,
    hl: i32,
    e: &mut Error,
) -> bool {
    if s.size > 0 && cells(s, true) > 1 {
        expect_bytes(e, c"border", c"only one-cell chars", None);
        return false;
    }
    copy_border_char_bytes(&mut c.border_chars[idx], api_str_bytes(s));
    c.border_hl_ids[idx] = hl;
    true
}
fn parse_border(style: Object, c: &mut Config, e: &mut Error) {
    c.border = true;
    match decode_object(style) {
        ApiValue::Array(a) => {
            let n = a.size;
            if n == 0 || n > 8 || !n.is_power_of_two() {
                expect_bytes(e, c"border", c"1, 2, 4, or 8 chars", None);
                return;
            }
            for (i, &item) in api_array_slice(&a).iter().enumerate() {
                let mut hl = 0;
                let s = match decode_object(item) {
                    ApiValue::Array(pair) => {
                        let pair_items = api_array_slice(&pair);
                        if pair_items.is_empty() || pair_items.len() > 2 {
                            expect_bytes(e, c"border", c"1 or 2-item Array", None);
                            return;
                        }
                        let ApiValue::String(ch) = decode_object(pair_items[0]) else {
                            expect_bytes(e, c"border", c"Array of Strings", None);
                            return;
                        };
                        if let Some(&hl_obj) = pair_items.get(1) {
                            hl = helpers::hl_id(hl_obj, b"border char highlight", e);
                            if e.kind != -1 {
                                return;
                            }
                        }
                        ch
                    }
                    ApiValue::String(ch) => ch,
                    _ => {
                        expect_bytes(
                            e,
                            c"border",
                            c"String or Array",
                            Some(object_type_name(item.kind)),
                        );
                        return;
                    }
                };
                if !set_border_cell(c, i, &s, hl, e) {
                    return;
                }
            }
            expand_border_pattern(&mut c.border_chars, &mut c.border_hl_ids, n);
            if border_has_missing_corner(&c.border_chars) {
                expect_bytes(e, c"border", c"corner char between edge chars", None);
            }
        }
        ApiValue::String(s) => apply_border_preset(api_str_bytes(&s), c, e),
        _ => {}
    }
}
fn generate_error(wp: Option<LiveWindow<'_>>, attribute: &CStr, e: &mut Error) {
    if let Some(wref) = wp
        && wref.is_floating()
    {
        let text = format!(
            "Required: 'relative' when reconfiguring floating window {}",
            wref.handle()
        );
        fail(e, 1, text.as_bytes());
    } else {
        conflict(e, attribute, c"non-float window");
    }
}
/// Parses an 8-part comma-separated `'winborder'` option string into NUL-terminated 32-byte
/// slots, returning `None` if any part is empty or the count is not exactly 8.
fn parse_winborder_parts(value: &[u8]) -> Option<[[u8; 32]; 8]> {
    let mut parts = [[0u8; 32]; 8];
    let mut rest = value;
    let mut count = 0usize;
    while !rest.is_empty() {
        if count >= 8 {
            return None;
        }
        let (n, consumed) =
            reovim_base::text::copy_option_part_bytes(rest, b",", &mut parts[count]);
        if n == 0 || parts[count][0] == 0 {
            return None;
        }
        let skip = reovim_base::text::skip_to_option_part_offset(&rest[consumed..]);
        let advance = consumed + skip;
        if advance == 0 {
            return None;
        }
        rest = &rest[advance..];
        count += 1;
    }
    (count == 8).then_some(parts)
}

fn apply_winborder_bytes(c: &mut Config, value_bytes: &[u8], e: &mut Error) -> bool {
    if value_bytes.contains(&b',') {
        let Some(parts) = parse_winborder_parts(value_bytes) else {
            return false;
        };
        c.border = true;
        for (i, part) in parts.iter().enumerate() {
            let part_bytes = helpers::truncate_at_nul(part);
            let part_str = String {
                data: part.as_ptr().cast_mut(),
                size: part_bytes.len(),
            };
            if !set_border_cell(c, i, &part_str, 0, e) {
                return false;
            }
        }
        if border_has_missing_corner(&c.border_chars) {
            expect_bytes(e, c"border", c"corner char between edge chars", None);
        }
    } else {
        c.border = true;
        apply_border_preset(value_bytes, c, e);
    }
    e.kind == -1
}

pub(crate) fn parse_winborder(c: Option<&mut Config>, value: *mut u8, e: &mut Error) -> bool {
    let Some(c) = c else {
        return false;
    };
    apply_winborder_bytes(c, cstr_bytes(value), e)
}
fn parse_config(
    wp: Option<LiveWindow<'_>>,
    o: &Options,
    c: &mut Config,
    reconf: bool,
    e: &mut Error,
) -> bool {
    if parse_config_inner(wp, o, c, reconf, e) {
        return true;
    }
    let mut source = wp.map_or_else(defaults, |wref| wref.read(WIN_CONFIG));
    // SAFETY: `c` and `source` are initialized non-aliasing `Config` structs on the main thread.
    unsafe {
        window::reovim_merge_win_config(ptr::from_mut(c).cast(), ptr::addr_of_mut!(source).cast());
    }
    false
}
fn parse_config_inner(
    wp: Option<LiveWindow<'_>>,
    o: &Options,
    c: &mut Config,
    reconf: bool,
    e: &mut Error,
) -> bool {
    let mut relative = false;
    let mut relative_win = false;
    let mut split = false;
    if o.relative.size > 0 {
        let rel_bytes = api_str_bytes(&o.relative);
        if let Some(rel) = parse_relative(rel_bytes) {
            c.relative = rel;
        } else {
            invalid(e, c"relative", rel_bytes);
            return false;
        }
        if !(o.has(OptionKey::Row) && o.has(OptionKey::Col)) && !o.has(OptionKey::Bufpos) {
            required(e, c"'relative' requires 'row'/'col' or 'bufpos'");
            return false;
        }
        relative = true;
        c.external = false;
        if c.relative == FloatRelative::Win as i32 {
            relative_win = true;
            c.bufpos.line = -1;
        }
    } else if !o.external {
        if o.has(OptionKey::Vertical) || o.has(OptionKey::Split) {
            split = true;
            c.external = false;
        } else if wp.is_none() {
            required(e, c"'relative' or 'external' when creating a float");
            return false;
        }
    }
    if o.has(OptionKey::Vertical) && !split {
        conflict(e, c"vertical", c"floating windows");
        return false;
    }
    if o.has(OptionKey::Split) && !split {
        conflict(e, c"split", c"floating windows");
        return false;
    }
    if o.has(OptionKey::Split) {
        let split_bytes = api_str_bytes(&o.split);
        if let Some(dir) = parse_split(split_bytes) {
            c.split = dir;
        } else {
            invalid(e, c"split", split_bytes);
            return false;
        }
    }
    if o.has(OptionKey::Anchor) {
        if o.anchor.size == 0 {
            c.anchor = 0;
        }
        let anchor_bytes = api_str_bytes(&o.anchor);
        if let Some(anchor) = parse_anchor(anchor_bytes) {
            c.anchor = anchor;
        } else {
            invalid(e, c"anchor", anchor_bytes);
            return false;
        }
    }
    if o.has(OptionKey::Row) {
        if !relative || split {
            generate_error(wp, c"row", e);
            return false;
        }
        c.row = o.row;
    }
    if o.has(OptionKey::Col) {
        if !relative || split {
            generate_error(wp, c"col", e);
            return false;
        }
        c.col = o.col;
    }
    if o.has(OptionKey::Bufpos) {
        if !relative || split {
            generate_error(wp, c"bufpos", e);
            return false;
        }
        let Some(pos) = parse_bufpos_items(api_array_slice(&o.bufpos)) else {
            expect_bytes(e, c"bufpos", c"[row, col] array", None);
            return false;
        };
        c.bufpos = pos;
        if !o.has(OptionKey::Row) {
            c.row = FloatAnchor::from_raw(c.anchor).default_bufpos_row();
        }
        if !o.has(OptionKey::Col) {
            c.col = 0.0;
        }
    }
    if o.has(OptionKey::Width) {
        if o.width <= 0 {
            expect_bytes(e, c"width", c"positive Integer", None);
            return false;
        }
        c.width = o.width as i32;
    } else if !reconf && !split {
        required(e, c"width");
        return false;
    }
    if o.has(OptionKey::Height) {
        if o.height <= 0 {
            expect_bytes(e, c"height", c"positive Integer", None);
            return false;
        }
        c.height = o.height as i32;
    } else if !reconf && !split {
        required(e, c"height");
        return false;
    }
    if o.has(OptionKey::External) {
        c.external = o.external;
        if relative && c.external {
            conflict(e, c"relative", c"external");
            return false;
        }
        if c.external && !crate::ui::reovim_ui_has(6) {
            fail(e, 1, b"UI doesn't support external windows");
            return false;
        }
    }
    if o.has(OptionKey::Win) && c.external {
        conflict(e, c"win", c"external window");
        return false;
    }
    if relative_win
        || (o.has(OptionKey::Win)
            && !split
            && wp.is_some_and(LiveWindow::is_floating)
            && c.relative == FloatRelative::Win as i32)
    {
        let Some(target) = helpers::find_window_live(o.win, e) else {
            return false;
        };
        if wp.is_some_and(|wref| wref.as_ptr() == target.as_ptr()) {
            fail(e, 0, b"floating window cannot be relative to itself");
            return false;
        }
        c.window = target.handle();
    } else {
        if o.has(OptionKey::Win) {
            if !split && !relative && wp.is_none_or(|wref| !wref.is_floating()) {
                required(e, c"non-float with 'win' requires 'split' or 'vertical'");
                return false;
            }
            c.window = o.win;
        }
        if c.window == 0 {
            c.window = crate::value::window::host::curwin_live().map_or(0, LiveWindow::handle);
        }
    }
    if o.has(OptionKey::Focusable) {
        c.focusable = o.focusable;
        c.mouse = o.focusable;
    }
    if o.has(OptionKey::Mouse) {
        c.mouse = o.mouse;
    }
    if o.has(OptionKey::Zindex) {
        if split {
            conflict(e, c"zindex", c"non-float window");
            return false;
        }
        if o.zindex <= 0 {
            expect_bytes(e, c"zindex", c"positive Integer", None);
            return false;
        }
        c.zindex = o.zindex as i32;
    }
    if o.has(OptionKey::Title) {
        if split {
            conflict(e, c"title", c"non-float window");
            return false;
        }
        parse_bordertext(o.title, BorderTextKind::Title, c, e);
        if e.kind != -1 {
            return false;
        }
        let title_pos_bytes = api_str_bytes(&o.title_pos);
        match resolve_bordertext_pos(wp.is_none(), title_pos_bytes) {
            Ok(Some(align)) => c.title_pos = align,
            Ok(None) => {}
            Err(()) => {
                invalid(e, c"title_pos", title_pos_bytes);
                return false;
            }
        }
    } else if o.has(OptionKey::TitlePos) {
        required(e, c"'title' requires 'title_pos'");
        return false;
    }
    if o.has(OptionKey::Footer) {
        if split {
            conflict(e, c"footer", c"non-float window");
            return false;
        }
        parse_bordertext(o.footer, BorderTextKind::Footer, c, e);
        if e.kind != -1 {
            return false;
        }
        let footer_pos_bytes = api_str_bytes(&o.footer_pos);
        match resolve_bordertext_pos(wp.is_none(), footer_pos_bytes) {
            Ok(Some(align)) => c.footer_pos = align,
            Ok(None) => {}
            Err(()) => {
                invalid(e, c"footer_pos", footer_pos_bytes);
                return false;
            }
        }
    } else if o.has(OptionKey::FooterPos) {
        required(e, c"'footer' requires 'footer_pos'");
        return false;
    }
    if o.has(OptionKey::Border) {
        if split {
            conflict(e, c"border", c"non-float window");
            return false;
        }
        if o.border.kind != 0 {
            parse_border(o.border, c, e);
            if e.kind != -1 {
                return false;
            }
        }
    } else {
        let border = window_border_bytes();
        if !border.is_empty()
            && wp.is_none_or(|wref| !wref.is_floating())
            && !apply_winborder_bytes(c, border, e)
        {
            return false;
        }
    }
    if o.has(OptionKey::Style) {
        let style_bytes = api_str_bytes(&o.style);
        if let Some(style) = WinStyle::from_bytes(style_bytes) {
            c.style = style as i32;
        } else {
            invalid(e, c"style", style_bytes);
            return false;
        }
    }
    if o.has(OptionKey::Noautocmd) {
        if wp.is_some() && o.noautocmd != c.noautocmd {
            fail(e, 1, b"'noautocmd' cannot be changed on existing window");
            return false;
        }
        c.noautocmd = o.noautocmd;
    }
    if o.has(OptionKey::Fixed) {
        c.fixed = o.fixed;
    }
    if o.has(OptionKey::Hide) {
        c.hide = o.hide;
    }
    if o.has(OptionKey::CmdlineOffset) {
        c.cmdline_offset = o.cmdline_offset as i32;
    }
    true
}
fn split_dir(wref: LiveWindow<'_>) -> i32 {
    let Some(frame) = wref.frame() else {
        return 0;
    };
    let Some(parent) = frame.parent() else {
        return 0;
    };
    let next = frame.next().is_some();
    if parent.layout_raw() == 2 {
        if next { 2 } else { 3 }
    } else if next {
        0
    } else {
        1
    }
}
fn split_flags(split: i32, toplevel: bool) -> i32 {
    SplitDir::from_raw(split).split_flags(toplevel)
}
fn output_bordertext(out: &mut Options, c: &Config, kind: BorderTextKind, a: *mut Arena) {
    let (chunks, align) = match kind {
        BorderTextKind::Title => (c.title_chunks, c.title_pos),
        BorderTextKind::Footer => (c.footer_chunks, c.footer_pos),
    };
    let text = array_object(extmark::virtual_to_array(chunks, true, a));
    let pos = cstr_api_string(BorderTextAlign::from_raw(align).as_cstr());
    match kind {
        BorderTextKind::Title => {
            out.title = text;
            out.title_pos = pos;
            out.mark_all(&[OptionKey::Title, OptionKey::TitlePos]);
        }
        BorderTextKind::Footer => {
            out.footer = text;
            out.footer_pos = pos;
            out.mark_all(&[OptionKey::Footer, OptionKey::FooterPos]);
        }
    }
}
fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
fn get_config(id: i32, a: *mut Arena, e: &mut Error) -> Options {
    let mut out = Options::default();
    let Some(wref) = helpers::find_window_live(id, e) else {
        return out;
    };
    let cfg = wref.read(WIN_CONFIG);
    out.focusable = cfg.focusable;
    out.external = cfg.external;
    out.hide = cfg.hide;
    out.mouse = cfg.mouse;
    out.style = cstr_api_string(WinStyle::from_raw(cfg.style).as_cstr());
    out.mark_all(&[
        OptionKey::Focusable,
        OptionKey::External,
        OptionKey::Hide,
        OptionKey::Mouse,
        OptionKey::Style,
    ]);
    let floating = wref.is_floating();
    if floating {
        out.width = cfg.width as i64;
        out.height = cfg.height as i64;
        out.mark_all(&[OptionKey::Width, OptionKey::Height]);
        if !cfg.external {
            if cfg.relative == FloatRelative::Win as i32 {
                out.win = cfg.window;
                out.mark(OptionKey::Win);
            }
            out.anchor = cstr_api_string(FloatAnchor::from_raw(cfg.anchor).as_cstr());
            out.row = cfg.row;
            out.col = cfg.col;
            out.zindex = cfg.zindex as i64;
            out.mark_all(&[
                OptionKey::Anchor,
                OptionKey::Row,
                OptionKey::Col,
                OptionKey::Zindex,
            ]);
        }
        let needs_bufpos =
            !cfg.external && cfg.relative == FloatRelative::Win as i32 && cfg.bufpos.line >= 0;
        if needs_bufpos || cfg.border {
            // SAFETY: `wref` is a live `WindowRef` whose embedded `border_chars` outlives the call,
            // and `a` is null or a valid writable `Arena` on the main thread.
            unsafe {
                if needs_bufpos {
                    out.bufpos = helpers::arena_array_from_slice(
                        a,
                        &[
                            integer(cfg.bufpos.line as i64),
                            integer(cfg.bufpos.col as i64),
                        ],
                    );
                    out.mark(OptionKey::Bufpos);
                }
                if cfg.border {
                    let c = wref.field_ptr(win::CONFIG).cast::<Config>();
                    let border_items: [Object; 8] = core::array::from_fn(|i| {
                        let s = borrowed_cstrn(&(*c).border_chars[i]);
                        let name = crate::highlight_group::boundary::reovim_group_syn_id2name(
                            cfg.border_hl_ids[i],
                        );
                        let name_bytes = cstr_bytes(name);
                        if !name_bytes.is_empty() {
                            let hl_str = String {
                                data: name_bytes.as_ptr().cast_mut(),
                                size: name_bytes.len(),
                            };
                            let pair = helpers::arena_array_from_slice(
                                a,
                                &[string_object(s), string_object(hl_str)],
                            );
                            array_object(pair)
                        } else {
                            string_object(s)
                        }
                    });
                    out.border = array_object(helpers::arena_array_from_slice(a, &border_items));
                }
            }
        }
        if cfg.border {
            if cfg.title {
                output_bordertext(&mut out, &cfg, BorderTextKind::Title, a);
            }
            if cfg.footer {
                output_bordertext(&mut out, &cfg, BorderTextKind::Footer, a);
            }
        } else {
            out.border = string_object(cstr_api_string(c"none"));
        }
        out.mark(OptionKey::Border);
    } else if !cfg.external {
        out.width = wref.width() as i64;
        out.height = wref.height() as i64;
        out.split = cstr_api_string(SplitDir::from_raw(split_dir(wref)).as_cstr());
        out.mark_all(&[OptionKey::Width, OptionKey::Height, OptionKey::Split]);
    }
    out.relative = cstr_api_string(if floating && !cfg.external {
        FloatRelative::from_raw(cfg.relative).as_cstr()
    } else {
        c""
    });
    out.mark(OptionKey::Relative);
    if cfg.cmdline_offset < i32::MAX {
        out.cmdline_offset = cfg.cmdline_offset as i64;
        out.mark(OptionKey::CmdlineOffset);
    }
    out
}
fn can_move(wref: LiveWindow<'_>, tp: *mut c_void, e: &mut Error) -> bool {
    let win = wref.as_ptr();
    let current_tab =
        crate::value::window::host::curtab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    let native_tab = native_tab_arg(tp, current_tab);
    // SAFETY: `wref` and `tp` are live editor pointers on the main thread.
    unsafe {
        if window::reovim_one_window(win, native_tab) {
            fail(e, 0, b"Cannot move last non-floating window");
            return false;
        }
        if wref.read(win::LOCKED) {
            fail(e, 0, b"Cannot move window to another tabpage whilst in use");
            return false;
        }
        if window::reovim_window_layout_locked_err(
            crate::value::window::COMMAND_SIZE,
            ptr::from_mut(e).cast(),
        ) {
            return false;
        }
        if *crate::startup::globals_retired::textlock
            .get()
            .cast_const()
            .cast::<i32>()
            != 0
            || crate::command::lifecycle::reovim_cmd_expression_locked()
        {
            fail(
                e,
                0,
                helpers::truncate_at_nul(&crate::startup::globals_retired::e_textlock.0),
            );
            return false;
        }
        if crate::value::window::host::is_window_aucmd(wref) {
            fail(e, 0, b"Cannot move autocmd window to another tabpage");
            return false;
        }
        if win == crate::value::window::host::command_win_ptr()
            || win == crate::value::window::host::cmdwin_old_win_ptr()
        {
            fail(
                e,
                0,
                helpers::truncate_at_nul(&crate::startup::globals_retired::e_cmdwin.0),
            );
            return false;
        }
        true
    }
}
fn find_altwin(wref: LiveWindow<'_>, tp: *mut c_void) -> *mut c_void {
    let win = wref.as_ptr();
    let current_tab =
        crate::value::window::host::curtab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    let native_tab = native_tab_arg(tp, current_tab);
    // SAFETY: `wref` and `tp` are live editor pointers on the main thread.
    unsafe {
        if wref.is_floating() {
            window::reovim_win_float_find_altwin(win, native_tab)
        } else {
            let mut direction = 0;
            window::reovim_winframe_find_altwin(win, &mut direction, native_tab, ptr::null_mut())
        }
    }
}
fn new_float(win: *mut c_void, c: &Config, e: &mut Error) -> *mut c_void {
    let mut snapshot = *c;
    // SAFETY: `win` is null or a live window pointer on the main thread.
    unsafe {
        window::reovim_win_new_float(
            win,
            false,
            ptr::addr_of_mut!(snapshot).cast(),
            ptr::from_mut(e).cast(),
        )
    }
}
fn minimal_style(wref: LiveWindow<'_>) {
    let win = wref.as_ptr();
    // SAFETY: `wref` is a live `WindowRef` on the main thread.
    unsafe {
        window::reovim_win_set_minimal_style(win);
        crate::value::window::eval_retired::reovim_buffer_didset_options(win, true);
        crate::cursor::viewport::reovim_changed_window_setting(win);
    }
}
fn open_window(bid: i32, enter: bool, o: &Options, e: &mut Error) -> i32 {
    let Some(b) = helpers::find_buffer_live(bid, e) else {
        return 0;
    };
    if (reovim_base::editor_globals::cmdwin_type() != 0 && enter)
        || b.as_ptr() == crate::value::window::host::cmdwin_buffer_ptr()
    {
        fail(
            e,
            0,
            helpers::truncate_at_nul(&crate::startup::globals_retired::e_cmdwin.0),
        );
        return 0;
    }
    let mut c = defaults();
    if !parse_config(None, o, &mut c, false, e) {
        return 0;
    }
    if c.noautocmd {
        crate::value::window::eval_retired::reovim_window_block(true);
    }
    let _block_guard = WindowBlockGuard {
        active: c.noautocmd,
    };
    open_window_inner(b, enter, o, &mut c, e)
}
fn open_window_inner(
    b: LiveBuffer<'_>,
    enter: bool,
    o: &Options,
    c: &mut Config,
    e: &mut Error,
) -> i32 {
    let split = o.has(OptionKey::Split) || o.has(OptionKey::Vertical);
    let mut tp =
        crate::value::window::host::curtab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    let curwin_ptr =
        crate::value::window::host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    let mut parent = if o.win == 0 {
        curwin_ptr
    } else {
        ptr::null_mut()
    };
    if o.win > 0 {
        let Some(parent_live) = helpers::find_window_live(c.window, e) else {
            return 0;
        };
        if split && parent_live.is_floating() {
            fail(e, 0, b"Cannot split a floating window");
            return 0;
        }
        parent = parent_live.as_ptr();
        tp = window::reovim_win_find_tabpage(parent);
    }
    if !split
        && crate::value::window::host::curwin_live()
            .and_then(LiveWindow::buffer)
            .is_some_and(|cb| cb.read(buf::SPLIT_LOCK) != 0)
    {
        fail(e, 0, b"E1159: Cannot open a float when closing the buffer");
        return 0;
    }
    // SAFETY: `b` is a live buffer pointer and window creation runs on the main thread.
    let (wref, tp) = unsafe {
        let win = if split {
            if !window::reovim_check_split_disallowed_err(
                if parent.is_null() { curwin_ptr } else { parent },
                ptr::from_mut(e).cast(),
            ) {
                return 0;
            }
            if o.has(OptionKey::Vertical) && !o.has(OptionKey::Split) {
                c.split = SplitDir::resolve_vertical(
                    o.vertical,
                    None,
                    crate::value::window::host::split_right_val(),
                    crate::value::window::host::split_below_val(),
                ) as i32;
            }
            let flags = split_flags(c.split, parent.is_null()) | 512i32;
            let vertical = flags & 2 != 0;
            let size = if vertical { c.width } else { c.height };
            let mut saved = helpers::TryState::default();
            helpers::try_enter(&mut saved);
            let created = if parent.is_null() || parent == curwin_ptr {
                window::reovim_win_split_ins(size, flags, ptr::null_mut(), 0, ptr::null_mut())
            } else {
                let mut switched = mem::MaybeUninit::<window::SwitchWin>::uninit();
                let result = window::reovim_switch_win(switched.as_mut_ptr(), parent, tp, true);
                debug_assert_eq!(result, 1);
                let created =
                    window::reovim_win_split_ins(size, flags, ptr::null_mut(), 0, ptr::null_mut());
                window::reovim_restore_win(switched.as_mut_ptr(), true);
                created
            };
            helpers::try_leave(&saved, e);
            if let Some(created_ref) = LiveWindow::from_raw(created) {
                *created_ref.field_ptr(win::CONFIG).cast::<Config>() = *c;
                if size > 0 {
                    if vertical && created_ref.width() != size {
                        window::reovim_win_setwidth_win(size, created);
                    } else if !vertical && created_ref.height() != size {
                        window::reovim_win_setheight_win(size, created);
                    }
                }
            }
            created
        } else {
            new_float(ptr::null_mut(), c, e)
        };
        let Some(wref) = LiveWindow::from_raw(win) else {
            if e.kind == -1 {
                fail(e, 0, b"Failed to create window")
            }
            return 0;
        };
        if c.cmdline_offset < i32::MAX {
            *crate::startup::globals_retired::cmdline_win
                .get()
                .cast::<*mut c_void>() = win;
        }
        let mut reference = window::BufferRef {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        };
        crate::storage::buffer::reovim_buffer_reference(
            ptr::addr_of_mut!(reference).cast(),
            b.as_ptr(),
        );
        if !c.noautocmd {
            let mut switched = mem::MaybeUninit::<window::SwitchWin>::uninit();
            let result = window::reovim_switch_win_noblock(switched.as_mut_ptr(), win, tp, true);
            debug_assert_eq!(result, 1);
            let curbuf = crate::value::window::host::curbuf_live()
                .map_or(ptr::null_mut(), LiveBuffer::as_ptr);
            if crate::value::window::eval_retired::reovim_buffer_apply_event(
                crate::value::window::EVENT_WINNEW,
                ptr::null_mut(),
                curbuf,
            ) {
                tp = window::reovim_win_find_tabpage(win);
            }
            window::reovim_restore_win_noblock(switched.as_mut_ptr(), true);
        }
        if !tp.is_null() && enter {
            window::reovim_goto_tabpage_win(tp, win);
            tp = window::reovim_win_find_tabpage(win);
        }
        if !tp.is_null()
            && window::reovim_bufref_valid(&mut reference)
            && b.as_ptr() != wref.read(win::BUFFER)
        {
            let curwin_now = crate::value::window::host::curwin_live()
                .map_or(ptr::null_mut(), LiveWindow::as_ptr);
            let _autocmd_guard =
                super::window::AutocmdBlockGuard::enter(curwin_now != win && !c.noautocmd);
            window::reovim_win_set_buf(win, b.as_ptr(), ptr::from_mut(e).cast());
            if !c.noautocmd {
                tp = window::reovim_win_find_tabpage(win);
            }
        }
        (wref, tp)
    };
    if tp.is_null() {
        helpers::clear_error_ref(e);
        fail(e, 0, b"Window was closed immediately");
        return 0;
    }
    if c.style == WinStyle::Minimal as i32 {
        minimal_style(wref);
    }
    wref.handle()
}
fn set_config(id: i32, o: &Options, e: &mut Error) {
    let Some(wref) = helpers::find_window_live(id, e) else {
        return;
    };
    let win = wref.as_ptr();
    let was_split = !wref.is_floating();
    let mut c = wref.read(WIN_CONFIG);
    let old_style = c.style;
    let split = o.relative.size == 0
        && !(o.has(OptionKey::External) && o.external)
        && (o.has(OptionKey::Split) || o.has(OptionKey::Vertical) || was_split);
    if !parse_config(Some(wref), o, &mut c, !was_split || split, e) {
        return;
    }
    if split {
        if !config_split(wref, o, &mut c, e) {
            return;
        }
    } else if !config_float(wref, o, &c, e) {
        return;
    }
    if c.style == WinStyle::Minimal as i32 && old_style != c.style {
        minimal_style(wref);
    }
    // SAFETY: `cmdline_win` global slot access runs on the editor main thread.
    unsafe {
        if c.cmdline_offset < i32::MAX {
            *crate::startup::globals_retired::cmdline_win
                .get()
                .cast::<*mut c_void>() = win;
        } else if win
            == *crate::startup::globals_retired::cmdline_win
                .get()
                .cast_const()
                .cast::<*mut c_void>()
            && c.cmdline_offset == i32::MAX
        {
            *crate::startup::globals_retired::cmdline_win
                .get()
                .cast::<*mut c_void>() = ptr::null_mut();
        }
    }
}
fn restore_current(wref: LiveWindow<'_>, moving: bool) {
    let win = wref.as_ptr();
    let current_tab =
        crate::value::window::host::curtab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    // SAFETY: `wref` is checked against the current tabpage before calling `reovim_win_goto`.
    unsafe {
        if moving && window::reovim_tabpage_win_valid(current_tab, win) {
            window::reovim_win_goto(win);
        }
    }
}
fn config_float(wref: LiveWindow<'_>, o: &Options, c: &Config, e: &mut Error) -> bool {
    let win = wref.as_ptr();
    let mut tp = window::reovim_win_find_tabpage(win);
    let mut parent = win;
    let mut parent_tp = tp;
    if o.has(OptionKey::Win) {
        let Some(parent_live) = helpers::find_window_live(c.window, e) else {
            return false;
        };
        parent = parent_live.as_ptr();
        parent_tp = window::reovim_win_find_tabpage(parent);
    }
    // SAFETY: `wref` is a live `WindowRef` and float reconfiguration runs on the main thread.
    unsafe {
        let mut moving = false;
        let mut alt = ptr::null_mut();
        if tp != parent_tp {
            if !can_move(wref, tp, e) {
                return false;
            }
            alt = find_altwin(wref, tp);
            debug_assert!(!alt.is_null());
            let is_curwin =
                crate::value::window::host::curwin_live().is_some_and(|cw| cw.as_ptr() == win);
            if is_curwin {
                moving = true;
                window::reovim_win_goto(alt);
                if crate::value::window::host::curwin_live().is_some_and(|cw| cw.as_ptr() == win) {
                    let message = format!("Failed to switch away from window {}", wref.handle());
                    fail(e, 0, message.as_bytes());
                    return false;
                }
                tp = window::reovim_win_find_tabpage(win);
                parent_tp = window::reovim_win_find_tabpage(parent);
                if tp.is_null() || parent_tp.is_null() {
                    fail(e, 0, b"Target windows were closed");
                    restore_current(wref, moving);
                    return false;
                }
                if tp != parent_tp && !can_move(wref, tp, e) {
                    restore_current(wref, moving);
                    return false;
                }
                alt = find_altwin(wref, tp);
                debug_assert!(!alt.is_null());
            }
        }
        if !wref.is_floating() {
            if new_float(win, c, e).is_null() {
                restore_current(wref, moving);
                return false;
            }
            crate::screen::reovim_redraw_later(win, 40i32);
        }
        if tp != parent_tp {
            let current_tab = crate::value::window::host::curtab_live()
                .map_or(ptr::null_mut(), LiveTabpage::as_ptr);
            window::reovim_win_remove(win, native_tab_arg(tp, current_tab));
            let append_tp = native_tab_arg(parent_tp, current_tab);
            let last = window::reovim_lastwin_nofloating(append_tp);
            window::reovim_win_append(last, win, append_tp);
            if tp != current_tab
                && let Some(mut tp_mut) = LiveTabpageMut::from_raw(tp)
                && tp_mut
                    .as_ref()
                    .current_win()
                    .is_some_and(|w| w.as_ptr() == win)
            {
                tp_mut.set_current_win(WindowRef::from_raw(alt));
            }
            compositor::reovim_ui_comp_remove_grid(wref.field_ptr(win::GRID).cast());
            crate::screen::reovim_redraw_later(win, 40i32);
            crate::screen::reovim_set_must_redraw(40i32);
        }
        let mut snapshot = *c;
        window::reovim_win_config_float(win, ptr::addr_of_mut!(snapshot).cast());
        true
    }
}
fn resize_split(wref: LiveWindow<'_>, o: &Options, c: &mut Config, was_split: bool) -> bool {
    let win = wref.as_ptr();
    if !was_split {
        clear_float_config_fields(c);
    }
    // SAFETY: `wref` is a live `WindowRef` on the main thread.
    unsafe {
        if o.has(OptionKey::Width) {
            window::reovim_win_setwidth_win(c.width, win);
        }
        if o.has(OptionKey::Height) {
            window::reovim_win_setheight_win(c.height, win);
        }
        window::reovim_merge_win_config(
            wref.field_ptr(win::CONFIG).cast(),
            ptr::from_mut(c).cast(),
        );
    }
    true
}
fn config_split(wref: LiveWindow<'_>, o: &Options, c: &mut Config, e: &mut Error) -> bool {
    let win = wref.as_ptr();
    let was_split = !wref.is_floating();
    let has_split = o.has(OptionKey::Split);
    let vertical = o.has(OptionKey::Vertical);
    let old = split_dir(wref);
    if vertical && !has_split {
        c.split = SplitDir::resolve_vertical(
            o.vertical,
            Some(SplitDir::from_raw(old)),
            crate::value::window::host::split_right_val(),
            crate::value::window::host::split_below_val(),
        ) as i32;
    }
    if (!vertical && !has_split) || (was_split && !o.has(OptionKey::Win) && old == c.split) {
        return resize_split(wref, o, c, was_split);
    }
    let mut parent = ptr::null_mut();
    let mut parent_tp = ptr::null_mut();
    let mut parent_floating = false;
    let mut parent_handle = 0;
    if o.win == 0 {
        if let Some(cw) = crate::value::window::host::curwin_live() {
            parent = cw.as_ptr();
            parent_floating = cw.is_floating();
            parent_handle = cw.handle();
        }
        parent_tp =
            crate::value::window::host::curtab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    } else if o.win > 0 {
        let Some(parent_live) = helpers::find_window_live(c.window, e) else {
            return false;
        };
        parent = parent_live.as_ptr();
        parent_floating = parent_live.is_floating();
        parent_handle = parent_live.handle();
        parent_tp = window::reovim_win_find_tabpage(parent);
    }
    let mut tp = window::reovim_win_find_tabpage(win);
    if !parent.is_null() {
        if parent_floating {
            fail(e, 0, b"Cannot split a floating window");
            return false;
        }
        if tp != parent_tp && !can_move(wref, tp, e) {
            return false;
        }
    }
    // SAFETY: `wref` is a live `WindowRef` and split reconfiguration runs on the main thread.
    unsafe {
        if !window::reovim_check_split_disallowed_err(win, ptr::from_mut(e).cast()) {
            return false;
        }
        let moving = crate::value::window::host::curwin_live().is_some_and(|cw| cw.as_ptr() == win)
            && !parent.is_null()
            && tp != parent_tp;
        if moving {
            let alt = find_altwin(wref, tp);
            debug_assert!(!alt.is_null());
            window::reovim_win_goto(alt);
            if crate::value::window::host::curwin_live().is_some_and(|cw| cw.as_ptr() == win) {
                let message = format!("Failed to switch away from window {}", wref.handle());
                fail(e, 0, message.as_bytes());
                return false;
            }
            tp = window::reovim_win_find_tabpage(win);
            if tp.is_null() || !window::reovim_win_valid_any_tab(parent) {
                fail(e, 0, b"Windows to split were closed");
                restore_current(wref, moving);
                return false;
            }
            if was_split == wref.is_floating()
                || LiveWindow::from_raw(parent).is_some_and(LiveWindow::is_floating)
            {
                fail(e, 0, b"Floating state of windows to split changed");
                restore_current(wref, moving);
                return false;
            }
        }
        let mut direction = 0;
        let mut unflat = ptr::null_mut();
        let alt;
        if was_split {
            let Some(frame_parent) = wref.frame().and_then(|f| f.parent()) else {
                fail(e, 0, b"Cannot move last non-floating window");
                restore_current(wref, moving);
                return false;
            };
            let current_tab = crate::value::window::host::curtab_live()
                .map_or(ptr::null_mut(), LiveTabpage::as_ptr);
            let native_tp = native_tab_arg(tp, current_tab);
            if !parent.is_null() && parent_handle == wref.handle() {
                let frames = core::iter::successors(frame_parent.child(), |fr| fr.next()).count();
                let mut neighbor = ptr::null_mut();
                if frames > 2 {
                    if frame_parent.parent().is_some() {
                        let adj = if c.split == 2 || c.split == 0 {
                            wref.next()
                        } else {
                            wref.prev()
                        };
                        neighbor = adj.map_or(ptr::null_mut(), LiveWindow::as_ptr);
                    }
                    alt =
                        window::reovim_winframe_remove(win, &mut direction, native_tp, &mut unflat);
                } else if frames == 2 {
                    alt =
                        window::reovim_winframe_remove(win, &mut direction, native_tp, &mut unflat);
                    neighbor = alt;
                } else {
                    fail(e, 0, b"Cannot split window into itself");
                    restore_current(wref, moving);
                    return false;
                }
                parent = neighbor;
            } else {
                alt = window::reovim_winframe_remove(win, &mut direction, native_tp, &mut unflat);
            }
        } else {
            let current_tab = crate::value::window::host::curtab_live()
                .map_or(ptr::null_mut(), LiveTabpage::as_ptr);
            alt = window::reovim_win_float_find_altwin(win, native_tab_arg(tp, current_tab));
        }
        let current_tab =
            crate::value::window::host::curtab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
        window::reovim_win_remove(win, native_tab_arg(tp, current_tab));
        if tp == current_tab {
            window::reovim_last_status(false);
            window::reovim_win_comp_pos();
        }
        let flags = split_flags(c.split, parent.is_null()) | 512i32;
        parent_tp = if parent.is_null() {
            current_tab
        } else {
            window::reovim_win_find_tabpage(parent)
        };
        let mut saved = helpers::TryState::default();
        helpers::try_enter(&mut saved);
        let need_switch = !parent.is_null()
            && crate::value::window::host::curwin_live().is_none_or(|cw| cw.as_ptr() != parent);
        let mut switched = mem::MaybeUninit::<window::SwitchWin>::uninit();
        if need_switch {
            let result = window::reovim_switch_win(switched.as_mut_ptr(), parent, parent_tp, true);
            debug_assert_eq!(result, 1);
        }
        let success = !window::reovim_win_split_ins(0, flags, win, 0, unflat).is_null();
        if !success {
            let prev_win = wref.prev().map_or(ptr::null_mut(), LiveWindow::as_ptr);
            let cur_tab_now = crate::value::window::host::curtab_live()
                .map_or(ptr::null_mut(), LiveTabpage::as_ptr);
            window::reovim_win_append(prev_win, win, native_tab_arg(tp, cur_tab_now));
        }
        if need_switch {
            window::reovim_restore_win(switched.as_mut_ptr(), true);
        }
        helpers::try_leave(&saved, e);
        if !success {
            if was_split {
                window::reovim_winframe_restore(win, direction, unflat);
            }
            if e.kind == -1 {
                let message = format!("Failed to move window {} into split", wref.handle());
                fail(e, 0, message.as_bytes());
            }
            restore_current(wref, moving);
            return false;
        }
        if tp != parent_tp
            && let Some(mut tp_mut) = LiveTabpageMut::from_raw(tp)
            && tp_mut
                .as_ref()
                .current_win()
                .is_some_and(|w| w.as_ptr() == win)
        {
            tp_mut.set_current_win(WindowRef::from_raw(alt));
        }
    }
    resize_split(wref, o, c, was_split)
}

// Retired `api/win_config.c`: the host table and the C entry points now live here.
// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
/// `reovim_api_win_config_host` from the retired `api/win_config.c`; every scalar is the
/// value of the original C initializer (checked by `tests/api_retired_buffer_verify.py`).
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `api/win_config.c`.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{
     // SAFETY: C API caller satisfies Neovim's `api/win_config.c` entry-point contract.
     unsafe{$body}
 }
}}
entry!("nvim_open_win",entry_nvim_open_win,(bid:i32,enter:bool,o:*const Options,e:*mut Error)->i32,open_window(bid,enter,&*o,&mut *e));
entry!("nvim_win_set_config",entry_nvim_win_set_config,(id:i32,o:*const Options,e:*mut Error)->(),set_config(id,&*o,&mut *e));
entry!("nvim_win_get_config",entry_nvim_win_get_config,(id:i32,a:*mut Arena,e:*mut Error)->Options,get_config(id,a,&mut *e));
entry!("parse_border_style",entry_parse_border_style,(style:Object,c:*mut Config,e:*mut Error)->(),parse_border(style,&mut *c,&mut *e));
entry!("parse_winborder",entry_parse_winborder,(c:*mut Config,value:*mut u8,e:*mut Error)->bool,parse_winborder(c.as_mut(),value,&mut *e));

#[allow(non_upper_case_globals)]
pub static reovim_api_win_config_host: u8 = 0;

fn copy_border_char_bytes(dst: &mut [u8; 32], src: &[u8]) {
    let len = src.len().min(31);
    dst[..len].copy_from_slice(&src[..len]);
    dst[len] = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_anchor_case_insensitive_and_rejects_unknown() {
        assert_eq!(parse_anchor(b"NW"), Some(0));
        assert_eq!(parse_anchor(b"ne"), Some(1));
        assert_eq!(parse_anchor(b"Sw"), Some(2));
        assert_eq!(parse_anchor(b"SE"), Some(3));
        assert_eq!(parse_anchor(b""), None);
        assert_eq!(parse_anchor(b"center"), None);
    }

    #[test]
    fn parse_relative_all_variants() {
        assert_eq!(parse_relative(b"editor"), Some(0));
        assert_eq!(parse_relative(b"WIN"), Some(1));
        assert_eq!(parse_relative(b"cursor"), Some(2));
        assert_eq!(parse_relative(b"mouse"), Some(3));
        assert_eq!(parse_relative(b"tabline"), Some(4));
        assert_eq!(parse_relative(b"laststatus"), Some(5));
        assert_eq!(parse_relative(b"unknown"), None);
    }

    #[test]
    fn parse_split_directions() {
        assert_eq!(parse_split(b"left"), Some(0));
        assert_eq!(parse_split(b"RIGHT"), Some(1));
        assert_eq!(parse_split(b"above"), Some(2));
        assert_eq!(parse_split(b"below"), Some(3));
        assert_eq!(parse_split(b"top"), None);
    }

    #[test]
    fn parse_bordertext_align_exact_match() {
        assert_eq!(parse_bordertext_align(b"left"), Some(0));
        assert_eq!(parse_bordertext_align(b"center"), Some(1));
        assert_eq!(parse_bordertext_align(b"right"), Some(2));
        assert_eq!(parse_bordertext_align(b"LEFT"), None);
        assert_eq!(parse_bordertext_align(b""), None);
    }

    #[test]
    fn border_preset_lookup_and_missing_corner_check() {
        assert!(border_preset_chars(b"single").is_some());
        assert!(border_preset_chars(b"double").is_some());
        assert!(border_preset_chars(b"rounded").is_some());
        assert!(border_preset_chars(b"shadow").is_some());
        assert!(border_preset_chars(b"solid").is_some());
        assert!(border_preset_chars(b"bold").is_some());
        assert!(border_preset_chars(b"unknown").is_none());

        let mut chars = [[0u8; 32]; 8];
        assert!(!border_has_missing_corner(&chars));
        chars[7][0] = b'|';
        chars[1][0] = b'-';
        assert!(border_has_missing_corner(&chars));
        chars[0][0] = b'+';
        assert!(!border_has_missing_corner(&chars));
    }

    #[test]
    fn expand_border_pattern_repeats_powers_of_two() {
        let mut chars = [[0u8; 32]; 8];
        let mut hl_ids = [0i32; 8];
        chars[0][0] = b'+';
        chars[1][0] = b'-';
        hl_ids[0] = 10;
        hl_ids[1] = 20;
        expand_border_pattern(&mut chars, &mut hl_ids, 2);
        assert_eq!(
            chars.map(|c| c[0]),
            [b'+', b'-', b'+', b'-', b'+', b'-', b'+', b'-']
        );
        assert_eq!(hl_ids, [10, 20, 10, 20, 10, 20, 10, 20]);
    }

    #[test]
    fn split_flags_combines_orientation_and_position() {
        assert_eq!(split_flags(0, false), 2 | 128);
        assert_eq!(split_flags(1, false), 2 | 64);
        assert_eq!(split_flags(2, true), 4 | 8);
        assert_eq!(split_flags(3, true), 4 | 16);
    }

    #[test]
    fn parse_winborder_parts_validates_exact_eight_nonempty_parts() {
        let parts = parse_winborder_parts(b"a,b,c,d,e,f,g,h").expect("8 parts");
        assert_eq!(parts.map(|p| p[0]), *b"abcdefgh");
        assert!(parse_winborder_parts(b"a,b,c,d,e,f,g").is_none());
        assert!(parse_winborder_parts(b"a,b,c,d,e,f,g,h,i").is_none());
        assert!(parse_winborder_parts(b"a,,c,d,e,f,g,h").is_none());
    }

    #[test]
    fn resolve_bordertext_pos_defaults_and_validates_alignment() {
        assert_eq!(resolve_bordertext_pos(true, b""), Ok(Some(0)));
        assert_eq!(resolve_bordertext_pos(false, b""), Ok(None));
        assert_eq!(resolve_bordertext_pos(false, b"left"), Ok(Some(0)));
        assert_eq!(resolve_bordertext_pos(false, b"center"), Ok(Some(1)));
        assert_eq!(resolve_bordertext_pos(false, b"right"), Ok(Some(2)));
        assert_eq!(resolve_bordertext_pos(true, b"top"), Err(()));
    }

    #[test]
    fn copy_border_char_bytes_truncates_and_nul_terminates() {
        let mut cell = [0xFFu8; 32];
        super::copy_border_char_bytes(&mut cell, "─".as_bytes());
        assert_eq!(&cell[..4], b"\xe2\x94\x80\0");

        let long = [b'x'; 40];
        super::copy_border_char_bytes(&mut cell, &long);
        assert_eq!(&cell[..31], &[b'x'; 31]);
        assert_eq!(cell[31], 0);
    }

    #[test]
    fn options_default_and_presence_bits_roundtrip() {
        let mut opts = Options::default();
        assert_eq!(opts.present, 0);
        assert!(!opts.has(OptionKey::Width));
        assert!(!opts.has(OptionKey::Border));

        opts.mark_all(&[OptionKey::Width, OptionKey::Height, OptionKey::Border]);
        assert!(opts.has(OptionKey::Width));
        assert!(opts.has(OptionKey::Height));
        assert!(opts.has(OptionKey::Border));
        assert!(!opts.has(OptionKey::Split));
    }

    #[test]
    fn typed_enums_roundtrip_and_resolve_vertical_split() {
        assert_eq!(FloatAnchor::from_raw(0).default_bufpos_row(), 1.0);
        assert_eq!(FloatAnchor::from_raw(1).default_bufpos_row(), 1.0);
        assert_eq!(FloatAnchor::from_raw(2).default_bufpos_row(), 0.0);
        assert_eq!(FloatAnchor::from_raw(3).default_bufpos_row(), 0.0);
        assert_eq!(FloatAnchor::from_raw(99), FloatAnchor::Nw);

        assert_eq!(FloatRelative::from_raw(1).as_cstr(), c"win");
        assert_eq!(FloatRelative::from_raw(5).as_cstr(), c"laststatus");
        assert_eq!(WinStyle::from_bytes(b""), Some(WinStyle::Default));
        assert_eq!(WinStyle::from_bytes(b"MINIMAL"), Some(WinStyle::Minimal));
        assert_eq!(WinStyle::from_bytes(b"other"), None);

        assert_eq!(
            SplitDir::resolve_vertical(true, None, false, false),
            SplitDir::Left
        );
        assert_eq!(
            SplitDir::resolve_vertical(true, None, true, false),
            SplitDir::Right
        );
        assert_eq!(
            SplitDir::resolve_vertical(true, Some(SplitDir::Right), false, false),
            SplitDir::Right
        );
        assert_eq!(
            SplitDir::resolve_vertical(false, None, false, true),
            SplitDir::Below
        );
        assert_eq!(
            SplitDir::resolve_vertical(false, Some(SplitDir::Below), false, false),
            SplitDir::Below
        );
        assert_eq!(
            SplitDir::resolve_vertical(false, Some(SplitDir::Above), false, false),
            SplitDir::Above
        );
    }

    #[test]
    fn parse_bufpos_items_validates_two_integers() {
        let valid = [integer(12), integer(34)];
        let parsed = parse_bufpos_items(&valid).expect("two integers");
        assert_eq!(parsed.line, 12);
        assert_eq!(parsed.col, 34);

        assert!(parse_bufpos_items(&[integer(12)]).is_none());
        assert!(parse_bufpos_items(&[integer(12), empty_object()]).is_none());
        assert!(parse_bufpos_items(&[integer(1), integer(2), integer(3)]).is_none());

        let cfg = empty_config();
        assert_eq!(cfg.width, 0);
        assert!(!cfg.border);
        assert!(cfg.title_chunks.items.is_null());
    }

    #[test]
    fn split_dir_and_float_enum_roundtrips_without_unsafe() {
        assert_eq!(SplitDir::from_raw(0).as_cstr(), c"left");
        assert_eq!(SplitDir::from_raw(1).as_cstr(), c"right");
        assert_eq!(SplitDir::from_raw(2).as_cstr(), c"above");
        assert_eq!(SplitDir::from_raw(3).as_cstr(), c"below");
        assert_eq!(SplitDir::from_raw(99).as_cstr(), c"left");

        assert_eq!(FloatRelative::from_raw(0).as_cstr(), c"editor");
        assert_eq!(FloatRelative::from_raw(1).as_cstr(), c"win");
        assert_eq!(FloatRelative::from_raw(2).as_cstr(), c"cursor");
        assert_eq!(FloatRelative::from_raw(3).as_cstr(), c"mouse");
        assert_eq!(FloatRelative::from_raw(4).as_cstr(), c"tabline");
        assert_eq!(FloatRelative::from_raw(5).as_cstr(), c"laststatus");

        assert_eq!(WinStyle::from_raw(0).as_cstr(), c"");
        assert_eq!(WinStyle::from_raw(1).as_cstr(), c"minimal");
        assert_eq!(WinStyle::from_bytes(b"minimal"), Some(WinStyle::Minimal));
        assert_eq!(WinStyle::from_bytes(b""), Some(WinStyle::Default));
        assert_eq!(WinStyle::from_bytes(b"other"), None);
    }

    #[test]
    fn clear_float_config_fields_resets_float_state_preserving_style_and_offset() {
        let mut cfg = Config {
            width: 40,
            height: 12,
            border: true,
            title: true,
            footer: true,
            zindex: 99,
            style: WinStyle::Minimal as i32,
            cmdline_offset: 7,
            ..Config::default()
        };
        clear_float_config_fields(&mut cfg);
        assert_eq!(cfg.width, 0);
        assert_eq!(cfg.height, 0);
        assert!(!cfg.border);
        assert!(!cfg.title);
        assert!(!cfg.footer);
        assert_eq!(cfg.zindex, 50);
        assert_eq!(cfg.style, WinStyle::Minimal as i32);
        assert_eq!(cfg.cmdline_offset, 7);
    }

    #[test]
    fn apply_border_preset_and_borrowed_cstrn_work_without_unsafe() {
        let mut cfg = Config {
            border: true,
            title: true,
            footer: true,
            ..Config::default()
        };
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        apply_border_preset(b"none", &mut cfg, &mut err);
        assert!(!cfg.border);
        assert!(!cfg.title);
        assert!(!cfg.footer);
        assert_eq!(err.kind, -1);

        cfg.border = true;
        apply_border_preset(b"rounded", &mut cfg, &mut err);
        assert_eq!(borrowed_cstrn(&cfg.border_chars[0]).size, "╭".len());
        assert_eq!(borrowed_cstrn(&cfg.border_chars[1]).size, "─".len());
        assert_eq!(cfg.border_hl_ids, [0; 8]);
        assert_eq!(borrowed_cstrn(&[0u8; 32]).size, 0);
    }

    #[test]
    fn decode_object_and_parse_border_reject_invalid_shapes_without_unsafe() {
        assert!(matches!(decode_object(empty_object()), ApiValue::Other));
        assert!(matches!(decode_object(integer(42)), ApiValue::Integer(42)));

        let mut cfg = Config::default();
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        assert!(!apply_winborder_bytes(&mut cfg, b"a,b,c", &mut err));
        assert!(!cfg.border);
        assert_eq!(err.kind, -1);
    }
}
