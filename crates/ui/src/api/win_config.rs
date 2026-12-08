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
            // SAFETY: Paired with `reovim_window_block(true)` when this guard was constructed.
            unsafe { crate::value::window::eval_retired::reovim_window_block(false) };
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

use super::helpers::{expect_cstr as expect, set_error as fail};
use crate::screen::{field, load as read};
unsafe fn invalid(e: *mut Error, name: &CStr, value: *const u8) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { helpers::reovim_api_api_err_invalid(e, name.as_ptr().cast(), value, 0, true) }
}
unsafe fn required(e: *mut Error, name: &CStr) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { helpers::reovim_api_api_err_required(e, name.as_ptr().cast()) }
}
unsafe fn conflict(e: *mut Error, name: &CStr, other: &CStr) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { helpers::reovim_api_api_err_conflict(e, name.as_ptr().cast(), other.as_ptr().cast()) }
}
unsafe fn defaults() -> Config {
    let mut c = empty_config();
    // SAFETY: `c` is a valid initialized `Config` passed to `reovim_window_init_config`.
    unsafe {
        crate::value::window::eval_retired::reovim_window_init_config(ptr::addr_of_mut!(c).cast());
    }
    c
}
unsafe fn cells(s: *const u8, len: usize, bounded: bool) -> i32 {
    // SAFETY: Caller supplies a valid string pointer and length for display-width calculation.
    unsafe {
        let g = &GridCtl;
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            s,
            len,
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
    if first.kind != 2 || second.kind != 2 {
        return None;
    }
    // SAFETY: `kind == 2` guarantees the `integer` union field is active in both `Object`s.
    let (line, col) = unsafe { (first.data.integer as i32, second.data.integer as i32) };
    Some(LinePosition { line, col })
}
unsafe fn parse_bordertext(text: Object, kind: BorderTextKind, c: *mut Config, e: *mut Error) {
    // SAFETY: Caller supplies valid `c` and `e` pointers and a live API `Object`.
    unsafe {
        if text.kind != 4 && text.kind != 5 {
            expect(
                e,
                c"title/footer",
                c"String or Array",
                helpers::reovim_api_api_typename(text.kind),
            );
            return;
        }
        if text.kind == 5 && text.data.array.size == 0 {
            expect(e, c"title/footer", c"non-empty Array", ptr::null());
            return;
        }
        let c = &mut *c;
        let (present, chunks, width) = match kind {
            BorderTextKind::Title => (&mut c.title, &mut c.title_chunks, &mut c.title_width),
            BorderTextKind::Footer => (&mut c.footer, &mut c.footer_chunks, &mut c.footer_width),
        };
        if text.kind == 4 {
            let s = text.data.string;
            if s.size == 0 {
                *present = false;
                return;
            }
            let items = allocation::reovim_xmalloc(mem::size_of::<VirtChunk>()).cast::<VirtChunk>();
            let copy = allocation::reovim_xmemdupz(s.data.cast(), helpers::bytes(s.data).len())
                .cast::<u8>();
            items.write(VirtChunk {
                text: copy,
                highlight: -1,
            });
            *chunks = NativeVec {
                size: 1,
                capacity: 1,
                items,
            };
            *width = cells(s.data, 0, false);
            *present = true;
            return;
        }
        *width = 0;
        *chunks = extmark::reovim_api_parse_virt_text(text.data.array, e, width);
        *present = true;
    }
}
fn resolve_bordertext_pos(is_new_window: bool, value: &[u8]) -> Result<Option<i32>, ()> {
    if value.is_empty() {
        return Ok(is_new_window.then_some(0));
    }
    parse_bordertext_align(value).map(Some).ok_or(())
}
unsafe fn parse_border(style: Object, c: *mut Config, e: *mut Error) {
    // SAFETY: Caller supplies valid `c` and `e` pointers and a live API `Object`.
    unsafe {
        let c = &mut *c;
        c.border = true;
        if style.kind == 5 {
            let a = style.data.array;
            let n = a.size;
            if n == 0 || n > 8 || !n.is_power_of_two() {
                expect(e, c"border", c"1, 2, 4, or 8 chars", ptr::null());
                return;
            }
            let items = if a.items.is_null() {
                &[]
            } else {
                slice::from_raw_parts(a.items, n)
            };
            for (i, &item) in items.iter().enumerate() {
                let mut hl = 0;
                let s = if item.kind == 5 {
                    let pair = item.data.array;
                    if pair.size == 0 || pair.size > 2 || pair.items.is_null() {
                        expect(e, c"border", c"1 or 2-item Array", ptr::null());
                        return;
                    }
                    let pair_items = slice::from_raw_parts(pair.items, pair.size);
                    if pair_items[0].kind != 4 {
                        expect(e, c"border", c"Array of Strings", ptr::null());
                        return;
                    }
                    if let Some(&hl_obj) = pair_items.get(1) {
                        hl = helpers::reovim_api_object_to_hl_id(
                            hl_obj,
                            c"border char highlight".as_ptr().cast(),
                            e,
                        );
                        if (*e).kind != -1 {
                            return;
                        }
                    }
                    pair_items[0].data.string
                } else if item.kind == 4 {
                    item.data.string
                } else {
                    expect(
                        e,
                        c"border",
                        c"String or Array",
                        helpers::reovim_api_api_typename(item.kind),
                    );
                    return;
                };
                if s.size > 0 && cells(s.data, s.size, true) > 1 {
                    expect(e, c"border", c"only one-cell chars", ptr::null());
                    return;
                }
                let src = if s.size > 0 && !s.data.is_null() {
                    slice::from_raw_parts(s.data, s.size)
                } else {
                    &[]
                };
                copy_border_char_bytes(&mut c.border_chars[i], src);
                c.border_hl_ids[i] = hl;
            }
            expand_border_pattern(&mut c.border_chars, &mut c.border_hl_ids, n);
            if border_has_missing_corner(&c.border_chars) {
                expect(e, c"border", c"corner char between edge chars", ptr::null());
            }
        } else if style.kind == 4 {
            let s = style.data.string;
            let text = helpers::bytes(s.data);
            if s.size == 0 || text == b"none" {
                c.border = false;
                c.title = false;
                c.footer = false;
                return;
            }
            if let Some(chars) = border_preset_chars(text) {
                for (i, s) in chars.iter().enumerate() {
                    c.border_chars[i] = [0; 32];
                    c.border_chars[i][..s.len()].copy_from_slice(s);
                }
                c.border_hl_ids = [0; 8];
                if text == b"shadow" {
                    let blend = crate::highlight_group::reovim_syn_check_group(
                        c"FloatShadow".as_ptr().cast(),
                        11,
                    );
                    let through = crate::highlight_group::reovim_syn_check_group(
                        c"FloatShadowThrough".as_ptr().cast(),
                        18,
                    );
                    for (i, id) in [
                        (2, through),
                        (3, blend),
                        (4, blend),
                        (5, blend),
                        (6, through),
                    ] {
                        c.border_hl_ids[i] = id
                    }
                }
                return;
            }
            invalid(e, c"border", s.data);
        }
    }
}
unsafe fn generate_error(wp: *mut c_void, attribute: &CStr, e: *mut Error) {
    unsafe {
        if !wp.is_null()
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                .read(reovim_state::typed_refs::win::FLOATING)
        {
            let text = format!(
                "Required: 'relative' when reconfiguring floating window {}",
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::HANDLE)
            );
            fail(e, 1, text.as_bytes());
        } else {
            conflict(e, attribute, c"non-float window");
        }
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

unsafe fn parse_winborder(c: *mut Config, value: *mut u8, e: *mut Error) -> bool {
    // SAFETY: Caller passes valid `c`/`e` pointers and a NUL-terminated `value` string.
    unsafe {
        if c.is_null() {
            return false;
        }
        let value_bytes = helpers::bytes(value);
        let style = if value_bytes.contains(&b',') {
            let Some(parts) = parse_winborder_parts(value_bytes) else {
                return false;
            };
            // The custom form accepts exactly eight parts; build the array from a stack slice.
            let objects: [Object; 8] = core::array::from_fn(|i| {
                string_object(helpers::reovim_api_cstr_to_string(parts[i].as_ptr()))
            });
            array_object(helpers::arena_array_from_slice(ptr::null_mut(), &objects))
        } else {
            string_object(helpers::reovim_api_cstr_to_string(value))
        };
        parse_border(style, c, e);
        helpers::reovim_api_api_free_object(style);
        (*e).kind == -1
    }
}
unsafe fn parse_config(
    wp: *mut c_void,
    o: *const Options,
    c: *mut Config,
    reconf: bool,
    e: *mut Error,
) -> bool {
    unsafe {
        if parse_config_inner(wp, &*o, &mut *c, reconf, e) {
            return true;
        }
        let mut source = if wp.is_null() {
            defaults()
        } else {
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                .field(reovim_state::typed_refs::win::CONFIG)
                .cast::<Config>()
                .read()
        };
        window::reovim_merge_win_config(c.cast(), ptr::addr_of_mut!(source).cast());
        false
    }
}
unsafe fn parse_config_inner(
    wp: *mut c_void,
    o: &Options,
    c: &mut Config,
    reconf: bool,
    e: *mut Error,
) -> bool {
    unsafe {
        let mut relative = false;
        let mut relative_win = false;
        let mut split = false;
        if o.relative.size > 0 {
            if let Some(rel) = parse_relative(helpers::bytes(o.relative.data)) {
                c.relative = rel;
            } else {
                invalid(e, c"relative", o.relative.data);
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
            } else if wp.is_null() {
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
            if let Some(dir) = parse_split(helpers::bytes(o.split.data)) {
                c.split = dir;
            } else {
                invalid(e, c"split", o.split.data);
                return false;
            }
        }
        if o.has(OptionKey::Anchor) {
            if o.anchor.size == 0 {
                c.anchor = 0;
            }
            if let Some(anchor) = parse_anchor(helpers::bytes(o.anchor.data)) {
                c.anchor = anchor;
            } else {
                invalid(e, c"anchor", o.anchor.data);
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
            let bufpos_items = if o.bufpos.items.is_null() {
                &[]
            } else {
                slice::from_raw_parts(o.bufpos.items, o.bufpos.size)
            };
            let Some(pos) = parse_bufpos_items(bufpos_items) else {
                expect(e, c"bufpos", c"[row, col] array", ptr::null());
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
                expect(e, c"width", c"positive Integer", ptr::null());
                return false;
            }
            c.width = o.width as i32;
        } else if !reconf && !split {
            required(e, c"width");
            return false;
        }
        if o.has(OptionKey::Height) {
            if o.height <= 0 {
                expect(e, c"height", c"positive Integer", ptr::null());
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
                && !wp.is_null()
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::FLOATING)
                && c.relative == FloatRelative::Win as i32)
        {
            let target = helpers::reovim_api_find_window_by_handle(o.win, e);
            if target.is_null() {
                return false;
            }
            if target == wp {
                fail(e, 0, b"floating window cannot be relative to itself");
                return false;
            }
            c.window = reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                .read(reovim_state::typed_refs::win::HANDLE);
        } else {
            if o.has(OptionKey::Win) {
                if !split
                    && !relative
                    && (wp.is_null()
                        || !reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                            .read(reovim_state::typed_refs::win::FLOATING))
                {
                    required(e, c"non-float with 'win' requires 'split' or 'vertical'");
                    return false;
                }
                c.window = o.win;
            }
            if c.window == 0 {
                c.window = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::HANDLE);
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
                expect(e, c"zindex", c"positive Integer", ptr::null());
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
            if (*e).kind != -1 {
                return false;
            }
            let title_pos_bytes: &[u8] = if o.title_pos.size == 0 {
                &[]
            } else {
                helpers::bytes(o.title_pos.data)
            };
            match resolve_bordertext_pos(wp.is_null(), title_pos_bytes) {
                Ok(Some(align)) => c.title_pos = align,
                Ok(None) => {}
                Err(()) => {
                    invalid(e, c"title_pos", o.title_pos.data);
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
            if (*e).kind != -1 {
                return false;
            }
            let footer_pos_bytes: &[u8] = if o.footer_pos.size == 0 {
                &[]
            } else {
                helpers::bytes(o.footer_pos.data)
            };
            match resolve_bordertext_pos(wp.is_null(), footer_pos_bytes) {
                Ok(Some(align)) => c.footer_pos = align,
                Ok(None) => {}
                Err(()) => {
                    invalid(e, c"footer_pos", o.footer_pos.data);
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
                if (*e).kind != -1 {
                    return false;
                }
            }
        } else {
            let border = *crate::options::host::window_border();
            if *border != 0
                && (wp.is_null()
                    || !reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                        .read(reovim_state::typed_refs::win::FLOATING))
                && !parse_winborder(c, border, e)
            {
                return false;
            }
        }
        if o.has(OptionKey::Style) {
            if let Some(style) = WinStyle::from_bytes(helpers::bytes(o.style.data)) {
                c.style = style as i32;
            } else {
                invalid(e, c"style", o.style.data);
                return false;
            }
        }
        if o.has(OptionKey::Noautocmd) {
            if !wp.is_null() && o.noautocmd != c.noautocmd {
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
}
unsafe fn split_dir(win: *mut c_void) -> i32 {
    unsafe {
        let frame = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::FRAME);
        if frame.is_null() {
            return 0;
        }
        let parent = read::<*mut c_void>(frame, crate::value::window::FRAME_PARENT);
        if parent.is_null() {
            return 0;
        }
        let next = !read::<*mut c_void>(frame, crate::value::window::FRAME_NEXT).is_null();
        if read::<i8>(parent, crate::value::window::FRAME_LAYOUT) as i32 == 2i32 {
            if next { 2 } else { 3 }
        } else if next {
            0
        } else {
            1
        }
    }
}
fn split_flags(split: i32, toplevel: bool) -> i32 {
    SplitDir::from_raw(split).split_flags(toplevel)
}
unsafe fn output_bordertext(
    out: &mut Options,
    c: *mut Config,
    kind: BorderTextKind,
    a: *mut Arena,
) {
    // SAFETY: Caller supplies a valid `Config` pointer and null/valid `Arena`.
    unsafe {
        let c = &*c;
        let (chunks, align) = match kind {
            BorderTextKind::Title => (c.title_chunks, c.title_pos),
            BorderTextKind::Footer => (c.footer_chunks, c.footer_pos),
        };
        let text = array_object(extmark::reovim_api_virt_text_to_array(chunks, true, a));
        let pos = helpers::borrowed(BorderTextAlign::from_raw(align).as_cstr().as_ptr().cast());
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
}
fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
unsafe fn get_config(id: i32, a: *mut Arena, e: *mut Error) -> Options {
    // SAFETY: Caller supplies valid `a` and `e` pointers under main-thread editor invariants.
    unsafe {
        let mut out = Options::default();
        let p = helpers::reovim_api_find_window_by_handle(id, e);
        if p.is_null() {
            return out;
        }
        let c = reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
            .field(reovim_state::typed_refs::win::CONFIG)
            .cast::<Config>();
        let cfg = &*c;
        out.focusable = cfg.focusable;
        out.external = cfg.external;
        out.hide = cfg.hide;
        out.mouse = cfg.mouse;
        out.style = helpers::borrowed(WinStyle::from_raw(cfg.style).as_cstr().as_ptr().cast());
        out.mark_all(&[
            OptionKey::Focusable,
            OptionKey::External,
            OptionKey::Hide,
            OptionKey::Mouse,
            OptionKey::Style,
        ]);
        let floating = reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
            .read(reovim_state::typed_refs::win::FLOATING);
        if floating {
            out.width = cfg.width as i64;
            out.height = cfg.height as i64;
            out.mark_all(&[OptionKey::Width, OptionKey::Height]);
            if !cfg.external {
                if cfg.relative == FloatRelative::Win as i32 {
                    out.win = cfg.window;
                    out.mark(OptionKey::Win);
                    if cfg.bufpos.line >= 0 {
                        out.bufpos = helpers::arena_array_from_slice(
                            a,
                            &[
                                integer(cfg.bufpos.line as i64),
                                integer(cfg.bufpos.col as i64),
                            ],
                        );
                        out.mark(OptionKey::Bufpos);
                    }
                }
                out.anchor =
                    helpers::borrowed(FloatAnchor::from_raw(cfg.anchor).as_cstr().as_ptr().cast());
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
            if cfg.border {
                let border_items: [Object; 8] = core::array::from_fn(|i| {
                    let s =
                        helpers::reovim_api_cstrn_as_string((*c).border_chars[i].as_mut_ptr(), 32);
                    let name = crate::highlight_group::boundary::reovim_group_syn_id2name(
                        cfg.border_hl_ids[i],
                    );
                    if *name != 0 {
                        let pair = helpers::arena_array_from_slice(
                            a,
                            &[string_object(s), string_object(helpers::borrowed(name))],
                        );
                        array_object(pair)
                    } else {
                        string_object(s)
                    }
                });
                out.border = array_object(helpers::arena_array_from_slice(a, &border_items));
                if cfg.title {
                    output_bordertext(&mut out, c, BorderTextKind::Title, a)
                }
                if cfg.footer {
                    output_bordertext(&mut out, c, BorderTextKind::Footer, a)
                }
            } else {
                out.border = string_object(helpers::borrowed(c"none".as_ptr().cast()));
            }
            out.mark(OptionKey::Border);
        } else if !cfg.external {
            out.width = reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .read(reovim_state::typed_refs::win::WIDTH) as i64;
            out.height = reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .read(reovim_state::typed_refs::win::HEIGHT) as i64;
            out.split =
                helpers::borrowed(SplitDir::from_raw(split_dir(p)).as_cstr().as_ptr().cast());
            out.mark_all(&[OptionKey::Width, OptionKey::Height, OptionKey::Split]);
        }
        out.relative = helpers::borrowed(
            if floating && !cfg.external {
                FloatRelative::from_raw(cfg.relative).as_cstr()
            } else {
                c""
            }
            .as_ptr()
            .cast(),
        );
        out.mark(OptionKey::Relative);
        if cfg.cmdline_offset < i32::MAX {
            out.cmdline_offset = cfg.cmdline_offset as i64;
            out.mark(OptionKey::CmdlineOffset);
        }
        out
    }
}
unsafe fn can_move(win: *mut c_void, tp: *mut c_void, e: *mut Error) -> bool {
    // SAFETY: Caller supplies valid `win`, `tp`, and `e` pointers.
    unsafe {
        let native_tab = native_tab_arg(tp, *crate::value::window::host::current_tab());
        if window::reovim_one_window(win, native_tab) {
            fail(e, 0, b"Cannot move last non-floating window");
            return false;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::LOCKED)
        {
            fail(e, 0, b"Cannot move window to another tabpage whilst in use");
            return false;
        }
        if window::reovim_window_layout_locked_err(crate::value::window::COMMAND_SIZE, e.cast()) {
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
                helpers::bytes((&raw const crate::startup::globals_retired::e_textlock).cast()),
            );
            return false;
        }
        if crate::value::window::eval_retired::reovim_window_aucmd(win) {
            fail(e, 0, b"Cannot move autocmd window to another tabpage");
            return false;
        }
        if win == *crate::value::window::host::command_win()
            || win == *crate::value::window::host::cmdwin_old_win()
        {
            fail(
                e,
                0,
                helpers::bytes((&raw const crate::startup::globals_retired::e_cmdwin).cast()),
            );
            return false;
        }
        true
    }
}
unsafe fn find_altwin(win: *mut c_void, tp: *mut c_void) -> *mut c_void {
    // SAFETY: Caller supplies valid `win` and `tp` pointers.
    unsafe {
        let native_tab = native_tab_arg(tp, *crate::value::window::host::current_tab());
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::FLOATING)
        {
            window::reovim_win_float_find_altwin(win, native_tab)
        } else {
            let mut direction = 0;
            window::reovim_winframe_find_altwin(win, &mut direction, native_tab, ptr::null_mut())
        }
    }
}
unsafe fn new_float(win: *mut c_void, c: &Config, e: *mut Error) -> *mut c_void {
    unsafe {
        let mut snapshot = *c;
        window::reovim_win_new_float(win, false, ptr::addr_of_mut!(snapshot).cast(), e.cast())
    }
}
unsafe fn minimal_style(win: *mut c_void) {
    unsafe {
        window::reovim_win_set_minimal_style(win);
        crate::value::window::eval_retired::reovim_buffer_didset_options(win, true);
        crate::cursor::viewport::reovim_changed_window_setting(win);
    }
}
unsafe fn open_window(bid: i32, enter: bool, o: *const Options, e: *mut Error) -> i32 {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(bid, e);
        if b.is_null() {
            return 0;
        }
        if (reovim_base::editor_globals::cmdwin_type() != 0 && enter)
            || b == *crate::value::window::host::cmdwin_buffer()
        {
            fail(
                e,
                0,
                helpers::bytes((&raw const crate::startup::globals_retired::e_cmdwin).cast()),
            );
            return 0;
        }
        let mut c = defaults();
        if !parse_config(ptr::null_mut(), o, &mut c, false, e) {
            return 0;
        }
        if c.noautocmd {
            crate::value::window::eval_retired::reovim_window_block(true)
        }
        let _block_guard = WindowBlockGuard {
            active: c.noautocmd,
        };
        open_window_inner(b, enter, &*o, &mut c, e)
    }
}
unsafe fn open_window_inner(
    b: *mut c_void,
    enter: bool,
    o: &Options,
    c: &mut Config,
    e: *mut Error,
) -> i32 {
    // SAFETY: Caller supplies valid buffer, options, config, and error pointers.
    unsafe {
        let split = o.has(OptionKey::Split) || o.has(OptionKey::Vertical);
        let mut tp = *crate::value::window::host::current_tab();
        let mut parent = if o.win == 0 {
            *crate::value::window::host::current_win()
        } else {
            ptr::null_mut()
        };
        if o.win > 0 {
            parent = helpers::reovim_api_find_window_by_handle(c.window, e);
            if parent.is_null() {
                return 0;
            }
            if split
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(parent)
                    .read(reovim_state::typed_refs::win::FLOATING)
            {
                fail(e, 0, b"Cannot split a floating window");
                return 0;
            }
            tp = window::reovim_win_find_tabpage(parent);
        }
        let win = if split {
            if !window::reovim_check_split_disallowed_err(
                if parent.is_null() {
                    *crate::value::window::host::current_win()
                } else {
                    parent
                },
                e.cast(),
            ) {
                return 0;
            }
            if o.has(OptionKey::Vertical) && !o.has(OptionKey::Split) {
                c.split = SplitDir::resolve_vertical(
                    o.vertical,
                    None,
                    *crate::value::window::host::split_right() != 0,
                    *crate::value::window::host::split_below() != 0,
                ) as i32;
            }
            let flags = split_flags(c.split, parent.is_null()) | 512i32;
            let vertical = flags & 2 != 0;
            let size = if vertical { c.width } else { c.height };
            let mut saved = helpers::TryState::default();
            helpers::reovim_api_try_enter(&mut saved);
            let created = if parent.is_null()
                || parent == *crate::value::window::host::current_win()
            {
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
            helpers::reovim_api_try_leave(&saved, e);
            if !created.is_null() {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(created)
                    .field(reovim_state::typed_refs::win::CONFIG)
                    .cast::<Config>() = *c;
                if size > 0 {
                    if vertical
                        && reovim_state::typed_refs::WindowRef::from_raw_unchecked(created)
                            .read(reovim_state::typed_refs::win::WIDTH)
                            != size
                    {
                        window::reovim_win_setwidth_win(size, created);
                    } else if !vertical
                        && reovim_state::typed_refs::WindowRef::from_raw_unchecked(created)
                            .read(reovim_state::typed_refs::win::HEIGHT)
                            != size
                    {
                        window::reovim_win_setheight_win(size, created);
                    }
                }
            }
            created
        } else {
            if read::<i32>(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::BUFFER)
                .cast(),
                148usize,
            ) != 0
            {
                fail(e, 0, b"E1159: Cannot open a float when closing the buffer");
                return 0;
            }
            new_float(ptr::null_mut(), c, e)
        };
        if win.is_null() {
            if (*e).kind == -1 {
                fail(e, 0, b"Failed to create window")
            }
            return 0;
        }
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
        crate::storage::buffer::reovim_buffer_reference(ptr::addr_of_mut!(reference).cast(), b);
        if !c.noautocmd {
            let mut switched = mem::MaybeUninit::<window::SwitchWin>::uninit();
            let result = window::reovim_switch_win_noblock(switched.as_mut_ptr(), win, tp, true);
            debug_assert_eq!(result, 1);
            if crate::value::window::eval_retired::reovim_buffer_apply_event(
                crate::value::window::EVENT_WINNEW,
                ptr::null_mut(),
                *crate::value::window::host::current_buf(),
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
            && b != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::BUFFER)
        {
            let _autocmd_guard = super::window::AutocmdBlockGuard::enter(
                *crate::value::window::host::current_win() != win && !c.noautocmd,
            );
            window::reovim_win_set_buf(win, b, e.cast());
            if !c.noautocmd {
                tp = window::reovim_win_find_tabpage(win);
            }
        }
        if tp.is_null() {
            helpers::reovim_api_api_clear_error(e);
            fail(e, 0, b"Window was closed immediately");
            return 0;
        }
        if c.style == WinStyle::Minimal as i32 {
            minimal_style(win)
        }
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::HANDLE)
    }
}
unsafe fn set_config(id: i32, o: *const Options, e: *mut Error) {
    // SAFETY: Caller supplies valid options and error pointers.
    unsafe {
        let win = helpers::reovim_api_find_window_by_handle(id, e);
        if win.is_null() {
            return;
        }
        let o = &*o;
        let was_split = !reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::FLOATING);
        let mut c = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::CONFIG)
            .cast::<Config>()
            .read();
        let old_style = c.style;
        let split = o.relative.size == 0
            && !(o.has(OptionKey::External) && o.external)
            && (o.has(OptionKey::Split) || o.has(OptionKey::Vertical) || was_split);
        if !parse_config(win, o, &mut c, !was_split || split, e) {
            return;
        }
        if split {
            if !config_split(win, o, &mut c, e) {
                return;
            }
        } else if !config_float(win, o, &c, e) {
            return;
        }
        if c.style == WinStyle::Minimal as i32 && old_style != c.style {
            minimal_style(win)
        }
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
unsafe fn restore_current(win: *mut c_void, moving: bool) {
    unsafe {
        if moving
            && window::reovim_tabpage_win_valid(*crate::value::window::host::current_tab(), win)
        {
            window::reovim_win_goto(win);
        }
    }
}
unsafe fn config_float(win: *mut c_void, o: &Options, c: &Config, e: *mut Error) -> bool {
    unsafe {
        let mut tp = window::reovim_win_find_tabpage(win);
        let mut parent = win;
        let mut parent_tp = tp;
        if o.has(OptionKey::Win) {
            parent = helpers::reovim_api_find_window_by_handle(c.window, e);
            if parent.is_null() {
                return false;
            }
            parent_tp = window::reovim_win_find_tabpage(parent);
        }
        let mut moving = false;
        let mut alt = ptr::null_mut();
        if tp != parent_tp {
            if !can_move(win, tp, e) {
                return false;
            }
            alt = find_altwin(win, tp);
            debug_assert!(!alt.is_null());
            if *crate::value::window::host::current_win() == win {
                moving = true;
                window::reovim_win_goto(alt);
                if *crate::value::window::host::current_win() == win {
                    let message = format!(
                        "Failed to switch away from window {}",
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::HANDLE)
                    );
                    fail(e, 0, message.as_bytes());
                    return false;
                }
                tp = window::reovim_win_find_tabpage(win);
                parent_tp = window::reovim_win_find_tabpage(parent);
                if tp.is_null() || parent_tp.is_null() {
                    fail(e, 0, b"Target windows were closed");
                    restore_current(win, moving);
                    return false;
                }
                if tp != parent_tp && !can_move(win, tp, e) {
                    restore_current(win, moving);
                    return false;
                }
                alt = find_altwin(win, tp);
                debug_assert!(!alt.is_null());
            }
        }
        if !reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::FLOATING)
        {
            if new_float(win, c, e).is_null() {
                restore_current(win, moving);
                return false;
            }
            crate::screen::reovim_redraw_later(win, 40i32);
        }
        if tp != parent_tp {
            let current_tab = *crate::value::window::host::current_tab();
            window::reovim_win_remove(win, native_tab_arg(tp, current_tab));
            let append_tp = native_tab_arg(parent_tp, current_tab);
            let last = window::reovim_lastwin_nofloating(append_tp);
            window::reovim_win_append(last, win, append_tp);
            if tp != current_tab
                && reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tp)
                    .read(reovim_state::typed_refs::tab::CURRENT)
                    == win
            {
                *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tp)
                    .field(reovim_state::typed_refs::tab::CURRENT) = alt;
            }
            compositor::reovim_ui_comp_remove_grid(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::GRID)
                    .cast(),
            );
            crate::screen::reovim_redraw_later(win, 40i32);
            crate::screen::reovim_set_must_redraw(40i32);
        }
        let mut snapshot = *c;
        window::reovim_win_config_float(win, ptr::addr_of_mut!(snapshot).cast());
        true
    }
}
unsafe fn resize_split(win: *mut c_void, o: &Options, c: *mut Config, was_split: bool) -> bool {
    // SAFETY: Caller supplies valid `win` and `c` pointers.
    unsafe {
        if o.has(OptionKey::Width) {
            window::reovim_win_setwidth_win((*c).width, win);
        }
        if o.has(OptionKey::Height) {
            window::reovim_win_setheight_win((*c).height, win);
        }
        if !was_split {
            window::reovim_clear_float_config(c.cast(), false);
        }
        window::reovim_merge_win_config(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::CONFIG)
                .cast(),
            c.cast(),
        );
        true
    }
}
unsafe fn config_split(win: *mut c_void, o: &Options, c: *mut Config, e: *mut Error) -> bool {
    // SAFETY: Caller supplies valid `win`, `c`, and `e` pointers.
    unsafe {
        let was_split = !reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::FLOATING);
        let has_split = o.has(OptionKey::Split);
        let vertical = o.has(OptionKey::Vertical);
        let old = split_dir(win);
        if vertical && !has_split {
            (*c).split = SplitDir::resolve_vertical(
                o.vertical,
                Some(SplitDir::from_raw(old)),
                *crate::value::window::host::split_right() != 0,
                *crate::value::window::host::split_below() != 0,
            ) as i32;
        }
        if (!vertical && !has_split) || (was_split && !o.has(OptionKey::Win) && old == (*c).split) {
            return resize_split(win, o, c, was_split);
        }
        let mut parent = ptr::null_mut();
        let mut parent_tp = ptr::null_mut();
        if o.win == 0 {
            parent = *crate::value::window::host::current_win();
            parent_tp = *crate::value::window::host::current_tab();
        } else if o.win > 0 {
            parent = helpers::reovim_api_find_window_by_handle((*c).window, e);
            if parent.is_null() {
                return false;
            }
            parent_tp = window::reovim_win_find_tabpage(parent);
        }
        let mut tp = window::reovim_win_find_tabpage(win);
        if !parent.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(parent)
                .read(reovim_state::typed_refs::win::FLOATING)
            {
                fail(e, 0, b"Cannot split a floating window");
                return false;
            }
            if tp != parent_tp && !can_move(win, tp, e) {
                return false;
            }
        }
        if !window::reovim_check_split_disallowed_err(win, e.cast()) {
            return false;
        }
        let moving = win == *crate::value::window::host::current_win()
            && !parent.is_null()
            && tp != parent_tp;
        if moving {
            let alt = find_altwin(win, tp);
            debug_assert!(!alt.is_null());
            window::reovim_win_goto(alt);
            if *crate::value::window::host::current_win() == win {
                let message = format!(
                    "Failed to switch away from window {}",
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::HANDLE)
                );
                fail(e, 0, message.as_bytes());
                return false;
            }
            tp = window::reovim_win_find_tabpage(win);
            if tp.is_null() || !window::reovim_win_valid_any_tab(parent) {
                fail(e, 0, b"Windows to split were closed");
                restore_current(win, moving);
                return false;
            }
            if was_split
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::FLOATING)
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(parent)
                    .read(reovim_state::typed_refs::win::FLOATING)
            {
                fail(e, 0, b"Floating state of windows to split changed");
                restore_current(win, moving);
                return false;
            }
        }
        let mut direction = 0;
        let mut unflat = ptr::null_mut();
        let alt;
        if was_split {
            let frame = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::FRAME);
            let frame_parent = read::<*mut c_void>(frame, crate::value::window::FRAME_PARENT);
            if frame_parent.is_null() {
                fail(e, 0, b"Cannot move last non-floating window");
                restore_current(win, moving);
                return false;
            }
            let native_tp = native_tab_arg(tp, *crate::value::window::host::current_tab());
            if !parent.is_null()
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(parent)
                    .read(reovim_state::typed_refs::win::HANDLE)
                    == reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::HANDLE)
            {
                let mut frames = 0;
                let mut fr = read::<*mut c_void>(frame_parent, crate::value::window::FRAME_CHILD);
                while !fr.is_null() {
                    frames += 1;
                    fr = read(fr, crate::value::window::FRAME_NEXT)
                }
                let mut neighbor = ptr::null_mut();
                if frames > 2 {
                    if !read::<*mut c_void>(frame_parent, crate::value::window::FRAME_PARENT)
                        .is_null()
                    {
                        neighbor = read(
                            win,
                            if (*c).split == 2 || (*c).split == 0 {
                                crate::value::window::WIN_NEXT
                            } else {
                                crate::value::window::WIN_PREV
                            },
                        );
                    }
                    alt =
                        window::reovim_winframe_remove(win, &mut direction, native_tp, &mut unflat);
                } else if frames == 2 {
                    alt =
                        window::reovim_winframe_remove(win, &mut direction, native_tp, &mut unflat);
                    neighbor = alt;
                } else {
                    fail(e, 0, b"Cannot split window into itself");
                    restore_current(win, moving);
                    return false;
                }
                parent = neighbor;
            } else {
                alt = window::reovim_winframe_remove(win, &mut direction, native_tp, &mut unflat);
            }
        } else {
            alt = window::reovim_win_float_find_altwin(
                win,
                native_tab_arg(tp, *crate::value::window::host::current_tab()),
            );
        }
        let current_tab = *crate::value::window::host::current_tab();
        window::reovim_win_remove(win, native_tab_arg(tp, current_tab));
        if tp == current_tab {
            window::reovim_last_status(false);
            window::reovim_win_comp_pos();
        }
        let flags = split_flags((*c).split, parent.is_null()) | 512i32;
        parent_tp = if parent.is_null() {
            current_tab
        } else {
            window::reovim_win_find_tabpage(parent)
        };
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        let need_switch = !parent.is_null() && parent != *crate::value::window::host::current_win();
        let mut switched = mem::MaybeUninit::<window::SwitchWin>::uninit();
        if need_switch {
            let result = window::reovim_switch_win(switched.as_mut_ptr(), parent, parent_tp, true);
            debug_assert_eq!(result, 1);
        }
        let success = !window::reovim_win_split_ins(0, flags, win, 0, unflat).is_null();
        if !success {
            window::reovim_win_append(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::PREV)
                    .cast(),
                win,
                native_tab_arg(tp, *crate::value::window::host::current_tab()),
            );
        }
        if need_switch {
            window::reovim_restore_win(switched.as_mut_ptr(), true);
        }
        helpers::reovim_api_try_leave(&saved, e);
        if !success {
            if was_split {
                window::reovim_winframe_restore(win, direction, unflat);
            }
            if (*e).kind == -1 {
                let message = format!(
                    "Failed to move window {} into split",
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::HANDLE)
                );
                fail(e, 0, message.as_bytes());
            }
            restore_current(win, moving);
            return false;
        }
        if tp != parent_tp
            && reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tp)
                .read(reovim_state::typed_refs::tab::CURRENT)
                == win
        {
            *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tp)
                .field(reovim_state::typed_refs::tab::CURRENT) = alt;
        }
        resize_split(win, o, c, was_split)
    }
}
macro_rules! export {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Host, Native configuration storage and API values retain original ABI and lifetimes.
 pub(crate) unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
export!(reovim_api_win_config_winborder,parse_winborder,(c:*mut Config,value:*mut u8,e:*mut Error)->bool);

// Retired `api/win_config.c`: the host table and the C entry points now live here.
// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
/// `reovim_api_win_config_host` from the retired `api/win_config.c`; every scalar is the
/// value of the original C initializer (checked by `tests/api_retired_buffer_verify.py`).
macro_rules! entry {($c:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the C entry point of the retired `api/win_config.c`.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
entry!("nvim_open_win",entry_nvim_open_win,open_window,(bid:i32,enter:bool,o:*const Options,e:*mut Error)->i32);
entry!("nvim_win_set_config",entry_nvim_win_set_config,set_config,(id:i32,o:*const Options,e:*mut Error)->());
entry!("nvim_win_get_config",entry_nvim_win_get_config,get_config,(id:i32,a:*mut Arena,e:*mut Error)->Options);
entry!("parse_border_style",entry_parse_border_style,parse_border,(style:Object,c:*mut Config,e:*mut Error)->());
entry!("parse_winborder",entry_parse_winborder,parse_winborder,(c:*mut Config,value:*mut u8,e:*mut Error)->bool);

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
}
