//! Window configuration parsing and layout ownership stay in one Rust boundary.
#![allow(clippy::too_many_arguments)]
use super::{extmark, helpers};
use crate::{
    allocation::{self, Arena},
    compositor,
    decoration::{
        ApiArray as Array, ApiData, ApiError as Error, ApiObject as Object, ApiString as String,
        NativeVec, VirtChunk,
    },
    grid::controller::Host as GridHost,
    value::window::{self, WindowHost},
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LinePosition {
    pub line: i32,
    pub col: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Config {
    pub window: i32,
    pub bufpos: LinePosition,
    pub height: i32,
    pub width: i32,
    pub row: f64,
    pub col: f64,
    pub anchor: i32,
    pub relative: i32,
    pub external: bool,
    pub focusable: bool,
    pub mouse: bool,
    pub split: i32,
    pub zindex: i32,
    pub style: i32,
    pub border: bool,
    pub shadow: bool,
    pub border_chars: [[u8; 32]; 8],
    pub border_hl_ids: [i32; 8],
    pub border_attr: [i32; 8],
    pub title: bool,
    pub title_pos: i32,
    pub title_chunks: NativeVec<VirtChunk>,
    pub title_width: i32,
    pub footer: bool,
    pub footer_pos: i32,
    pub footer_chunks: NativeVec<VirtChunk>,
    pub footer_width: i32,
    pub noautocmd: bool,
    pub fixed: bool,
    pub hide: bool,
    pub cmdline_offset: i32,
}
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
const EXTERNAL: usize = 0;
const FIXED: usize = 1;
const FOCUSABLE: usize = 2;
const FOOTER: usize = 3;
const FOOTER_POS: usize = 4;
const HIDE: usize = 5;
const HEIGHT: usize = 6;
const MOUSE: usize = 7;
const RELATIVE: usize = 8;
const ROW: usize = 9;
const STYLE: usize = 10;
const NOAUTOCMD: usize = 11;
const VERTICAL: usize = 12;
const WIN: usize = 13;
const WIDTH: usize = 14;
const ZINDEX: usize = 15;
const ANCHOR: usize = 16;
const BORDER: usize = 17;
const BUFPOS: usize = 18;
const COL: usize = 19;
const SPLIT: usize = 20;
const TITLE: usize = 21;
const TITLE_POS: usize = 22;
const CMDLINE: usize = 23;
unsafe fn read<T: Copy>(p: *mut c_void, o: usize) -> T {
    unsafe { p.byte_add(o).cast::<T>().read() }
}
unsafe fn field<T>(p: *mut c_void, o: usize) -> *mut T {
    unsafe { p.byte_add(o).cast() }
}
unsafe fn has(o: &Options, key: usize) -> bool {
    o.present & KEY_BITS[key] != 0
}
unsafe fn windows() -> &'static WindowHost {
    unsafe { &*(&raw const crate::api::window::reovim_window_host).cast() }
}
unsafe fn fail(e: *mut Error, kind: i32, text: &[u8]) {
    unsafe { helpers::set_error(&crate::api::helpers::reovim_api_helpers_host, e, kind, text) }
}
unsafe fn expect(e: *mut Error, name: &CStr, text: &CStr, actual: *const u8) {
    unsafe {
        helpers::expected(
            &crate::api::helpers::reovim_api_helpers_host,
            e,
            name.as_ptr().cast(),
            text.as_ptr().cast(),
            actual,
        )
    }
}
unsafe fn invalid(e: *mut Error, name: &CStr, value: *const u8) {
    unsafe {
        helpers::reovim_api_api_err_invalid(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            e,
            name.as_ptr().cast(),
            value,
            0,
            true,
        )
    }
}
unsafe fn required(e: *mut Error, name: &CStr) {
    unsafe {
        helpers::reovim_api_api_err_required(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            e,
            name.as_ptr().cast(),
        )
    }
}
unsafe fn conflict(e: *mut Error, name: &CStr, other: &CStr) {
    unsafe {
        helpers::reovim_api_api_err_conflict(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            e,
            name.as_ptr().cast(),
            other.as_ptr().cast(),
        )
    }
}
unsafe fn defaults() -> Config {
    unsafe {
        let mut c = mem::MaybeUninit::<Config>::uninit();
        crate::value::window::eval_retired::reovim_window_init_config(c.as_mut_ptr().cast());
        c.assume_init()
    }
}
unsafe fn cells(s: *const u8, len: usize, bounded: bool) -> i32 {
    unsafe {
        let g = &*(&raw const reovim_grid_host).cast::<GridHost>();
        let o = &*g.options();
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            s,
            len,
            bounded,
            &widths,
            o.unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *g.arabic() != 0 && *g.bidi() == 0,
        ) as i32
    }
}
unsafe fn enum_value(s: String, choices: &[&[u8]]) -> Option<i32> {
    unsafe {
        let value = helpers::bytes(s.data);
        choices
            .iter()
            .position(|c| value.eq_ignore_ascii_case(c))
            .map(|n| n as i32)
    }
}
unsafe fn parse_anchor(s: String, out: *mut i32) -> bool {
    unsafe {
        if s.size == 0 {
            *out = 0
        }
        if let Some(n) = enum_value(s, &[b"NW", b"NE", b"SW", b"SE"]) {
            *out = n;
            true
        } else {
            false
        }
    }
}
unsafe fn parse_relative(s: String, out: *mut i32) -> bool {
    unsafe {
        if let Some(n) = enum_value(
            s,
            &[
                b"editor",
                b"win",
                b"cursor",
                b"mouse",
                b"tabline",
                b"laststatus",
            ],
        ) {
            *out = n;
            true
        } else {
            false
        }
    }
}
unsafe fn parse_split(s: String, out: *mut i32) -> bool {
    unsafe {
        if let Some(n) = enum_value(s, &[b"left", b"right", b"above", b"below"]) {
            *out = n;
            true
        } else {
            false
        }
    }
}
unsafe fn parse_bufpos(a: Array, out: *mut LinePosition) -> bool {
    unsafe {
        if a.size != 2 || (*a.items).kind != 2 || (*a.items.add(1)).kind != 2 {
            return false;
        }
        *out = LinePosition {
            line: (*a.items).data.integer as i32,
            col: (*a.items.add(1)).data.integer as i32,
        };
        true
    }
}
unsafe fn parse_bordertext(text: Object, kind: i32, c: *mut Config, e: *mut Error) {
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
        let (present, chunks, width) = if kind == 0 {
            (&mut c.title, &mut c.title_chunks, &mut c.title_width)
        } else {
            (&mut c.footer, &mut c.footer_chunks, &mut c.footer_width)
        };
        if text.kind == 4 {
            let s = text.data.string;
            if s.size == 0 {
                *present = false;
                return;
            }
            let ah = crate::api::helpers::helpers_hf::allocation();
            let items =
                allocation::reovim_xmalloc(mem::size_of::<VirtChunk>(), ah).cast::<VirtChunk>();
            let copy = allocation::reovim_xmemdupz(s.data.cast(), helpers::bytes(s.data).len(), ah)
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
unsafe fn parse_bordertext_pos(
    wp: *mut c_void,
    s: String,
    kind: i32,
    c: *mut Config,
    e: *mut Error,
) -> bool {
    unsafe {
        let align = if kind == 0 {
            ptr::addr_of_mut!((*c).title_pos)
        } else {
            ptr::addr_of_mut!((*c).footer_pos)
        };
        if s.size == 0 {
            if wp.is_null() {
                *align = 0
            }
            return true;
        }
        let value = helpers::bytes(s.data);
        let n = if value == b"left" {
            0
        } else if value == b"center" {
            1
        } else if value == b"right" {
            2
        } else {
            invalid(
                e,
                if kind == 0 {
                    c"title_pos"
                } else {
                    c"footer_pos"
                },
                s.data,
            );
            return false;
        };
        *align = n;
        true
    }
}
unsafe fn parse_border(style: Object, c: *mut Config, e: *mut Error) {
    unsafe {
        let c = &mut *c;
        c.border = true;
        if style.kind == 5 {
            let a = style.data.array;
            let mut n = a.size;
            if n == 0 || n > 8 || !n.is_power_of_two() {
                expect(e, c"border", c"1, 2, 4, or 8 chars", ptr::null());
                return;
            }
            for i in 0..n {
                let item = *a.items.add(i);
                let mut hl = 0;
                let s = if item.kind == 5 {
                    let pair = item.data.array;
                    if pair.size == 0 || pair.size > 2 {
                        expect(e, c"border", c"1 or 2-item Array", ptr::null());
                        return;
                    }
                    if (*pair.items).kind != 4 {
                        expect(e, c"border", c"Array of Strings", ptr::null());
                        return;
                    }
                    if pair.size == 2 {
                        hl = helpers::reovim_api_object_to_hl_id(
                            &raw const crate::api::helpers::reovim_api_helpers_host,
                            *pair.items.add(1),
                            c"border char highlight".as_ptr().cast(),
                            e,
                        );
                        if (*e).kind != -1 {
                            return;
                        }
                    }
                    (*pair.items).data.string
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
                let len = s.size.min(31);
                if len > 0 {
                    ptr::copy_nonoverlapping(s.data, c.border_chars[i].as_mut_ptr(), len);
                }
                c.border_chars[i][len] = 0;
                c.border_hl_ids[i] = hl;
            }
            while n < 8 {
                ptr::copy_nonoverlapping(
                    c.border_chars.as_ptr(),
                    c.border_chars.as_mut_ptr().add(n),
                    n,
                );
                ptr::copy_nonoverlapping(
                    c.border_hl_ids.as_ptr(),
                    c.border_hl_ids.as_mut_ptr().add(n),
                    n,
                );
                n *= 2;
            }
            if (c.border_chars[7][0] != 0 && c.border_chars[1][0] != 0 && c.border_chars[0][0] == 0)
                || (c.border_chars[1][0] != 0
                    && c.border_chars[3][0] != 0
                    && c.border_chars[2][0] == 0)
                || (c.border_chars[3][0] != 0
                    && c.border_chars[5][0] != 0
                    && c.border_chars[4][0] == 0)
                || (c.border_chars[5][0] != 0
                    && c.border_chars[7][0] != 0
                    && c.border_chars[6][0] == 0)
            {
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
            for (name, chars) in STYLES {
                if text == name {
                    for (i, s) in chars.iter().enumerate() {
                        c.border_chars[i] = [0; 32];
                        c.border_chars[i][..s.len()].copy_from_slice(s);
                    }
                    c.border_hl_ids = [0; 8];
                    if name == b"shadow" {
                        let groups = (*(*(&raw const reovim_grid_host).cast::<GridHost>())
                            .options())
                        .highlight_groups();
                        let blend = crate::highlight_group::reovim_syn_check_group(
                            c"FloatShadow".as_ptr().cast(),
                            11,
                            groups,
                        );
                        let through = crate::highlight_group::reovim_syn_check_group(
                            c"FloatShadowThrough".as_ptr().cast(),
                            18,
                            groups,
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
            }
            invalid(e, c"border", s.data);
        }
    }
}
unsafe fn generate_error(wp: *mut c_void, attribute: &CStr, e: *mut Error) {
    unsafe {
        if !wp.is_null() && read::<bool>(wp, crate::value::window::WIN_FLOATING) {
            let text = format!(
                "Required: 'relative' when reconfiguring floating window {}",
                read::<i32>(wp, crate::value::window::WIN_HANDLE)
            );
            fail(e, 1, text.as_bytes());
        } else {
            conflict(e, attribute, c"non-float window");
        }
    }
}
unsafe fn parse_winborder(c: *mut Config, value: *mut u8, e: *mut Error) -> bool {
    unsafe {
        if c.is_null() {
            return false;
        }
        let helpers = &raw const crate::api::helpers::reovim_api_helpers_host;
        let style = if helpers::bytes(value).contains(&b',') {
            // The custom form accepts exactly eight parts; reserve that known bound once.
            let mut chars = helpers::reovim_api_arena_array(helpers, ptr::null_mut(), 8);
            let mut p = value;
            let mut part = [0u8; 32];
            while *p != 0 {
                if chars.size >= 8 {
                    helpers::reovim_api_api_free_array(helpers, chars);
                    return false;
                }
                let n = crate::options::reovim_copy_option_part(
                    &mut p,
                    part.as_mut_ptr(),
                    part.len(),
                    c",".as_ptr().cast_mut().cast(),
                    (*(&raw const reovim_grid_host).cast::<GridHost>()).options(),
                );
                if n == 0 || part[0] == 0 {
                    helpers::reovim_api_api_free_array(helpers, chars);
                    return false;
                }
                let text = helpers::reovim_api_cstr_to_string(helpers, part.as_ptr());
                chars.items.add(chars.size).write(Object {
                    kind: 4,
                    data: ApiData { string: text },
                });
                chars.size += 1;
            }
            if chars.size != 8 {
                helpers::reovim_api_api_free_array(helpers, chars);
                return false;
            }
            Object {
                kind: 5,
                data: ApiData { array: chars },
            }
        } else {
            Object {
                kind: 4,
                data: ApiData {
                    string: helpers::reovim_api_cstr_to_string(helpers, value),
                },
            }
        };
        parse_border(style, c, e);
        helpers::reovim_api_api_free_object(helpers, style);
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
            read::<Config>(wp, crate::value::window::WIN_CONFIG)
        };
        window::reovim_merge_win_config(
            c.cast(),
            ptr::addr_of_mut!(source).cast(),
            (&raw const crate::api::window::reovim_window_host).cast(),
        );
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
        let w = windows();
        let mut relative = false;
        let mut relative_win = false;
        let mut split = false;
        if o.relative.size > 0 {
            if !parse_relative(o.relative, &mut c.relative) {
                invalid(e, c"relative", o.relative.data);
                return false;
            }
            if !(has(o, ROW) && has(o, COL)) && !has(o, BUFPOS) {
                required(e, c"'relative' requires 'row'/'col' or 'bufpos'");
                return false;
            }
            relative = true;
            c.external = false;
            if c.relative == 1 {
                relative_win = true;
                c.bufpos.line = -1;
            }
        } else if !o.external {
            if has(o, VERTICAL) || has(o, SPLIT) {
                split = true;
                c.external = false;
            } else if wp.is_null() {
                required(e, c"'relative' or 'external' when creating a float");
                return false;
            }
        }
        if has(o, VERTICAL) && !split {
            conflict(e, c"vertical", c"floating windows");
            return false;
        }
        if has(o, SPLIT) && !split {
            conflict(e, c"split", c"floating windows");
            return false;
        }
        if has(o, SPLIT) && !parse_split(o.split, &mut c.split) {
            invalid(e, c"split", o.split.data);
            return false;
        }
        if has(o, ANCHOR) && !parse_anchor(o.anchor, &mut c.anchor) {
            invalid(e, c"anchor", o.anchor.data);
            return false;
        }
        if has(o, ROW) {
            if !relative || split {
                generate_error(wp, c"row", e);
                return false;
            }
            c.row = o.row;
        }
        if has(o, COL) {
            if !relative || split {
                generate_error(wp, c"col", e);
                return false;
            }
            c.col = o.col;
        }
        if has(o, BUFPOS) {
            if !relative || split {
                generate_error(wp, c"bufpos", e);
                return false;
            }
            if !parse_bufpos(o.bufpos, &mut c.bufpos) {
                expect(e, c"bufpos", c"[row, col] array", ptr::null());
                return false;
            }
            if !has(o, ROW) {
                c.row = if c.anchor & 2 != 0 { 0.0 } else { 1.0 };
            }
            if !has(o, COL) {
                c.col = 0.0;
            }
        }
        if has(o, WIDTH) {
            if o.width <= 0 {
                expect(e, c"width", c"positive Integer", ptr::null());
                return false;
            }
            c.width = o.width as i32;
        } else if !reconf && !split {
            required(e, c"width");
            return false;
        }
        if has(o, HEIGHT) {
            if o.height <= 0 {
                expect(e, c"height", c"positive Integer", ptr::null());
                return false;
            }
            c.height = o.height as i32;
        } else if !reconf && !split {
            required(e, c"height");
            return false;
        }
        if has(o, EXTERNAL) {
            c.external = o.external;
            if relative && c.external {
                conflict(e, c"relative", c"external");
                return false;
            }
            if c.external
                && !crate::ui::reovim_ui_has(
                    6,
                    (*(&raw const reovim_grid_host).cast::<GridHost>()).ui(),
                )
            {
                fail(e, 1, b"UI doesn't support external windows");
                return false;
            }
        }
        if has(o, WIN) && c.external {
            conflict(e, c"win", c"external window");
            return false;
        }
        if relative_win
            || (has(o, WIN)
                && !split
                && !wp.is_null()
                && read::<bool>(wp, crate::value::window::WIN_FLOATING)
                && c.relative == 1)
        {
            let target = helpers::reovim_api_find_window_by_handle(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                o.win,
                e,
            );
            if target.is_null() {
                return false;
            }
            if target == wp {
                fail(e, 0, b"floating window cannot be relative to itself");
                return false;
            }
            c.window = read(target, crate::value::window::WIN_HANDLE);
        } else {
            if has(o, WIN) {
                if !split
                    && !relative
                    && (wp.is_null() || !read::<bool>(wp, crate::value::window::WIN_FLOATING))
                {
                    required(e, c"non-float with 'win' requires 'split' or 'vertical'");
                    return false;
                }
                c.window = o.win;
            }
            if c.window == 0 {
                c.window = read(*w.current_win(), crate::value::window::WIN_HANDLE);
            }
        }
        if has(o, FOCUSABLE) {
            c.focusable = o.focusable;
            c.mouse = o.focusable;
        }
        if has(o, MOUSE) {
            c.mouse = o.mouse;
        }
        if has(o, ZINDEX) {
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
        if has(o, TITLE) {
            if split {
                conflict(e, c"title", c"non-float window");
                return false;
            }
            parse_bordertext(o.title, 0, c, e);
            if (*e).kind != -1 {
                return false;
            }
            if !parse_bordertext_pos(wp, o.title_pos, 0, c, e) {
                return false;
            }
        } else if has(o, TITLE_POS) {
            required(e, c"'title' requires 'title_pos'");
            return false;
        }
        if has(o, FOOTER) {
            if split {
                conflict(e, c"footer", c"non-float window");
                return false;
            }
            parse_bordertext(o.footer, 1, c, e);
            if (*e).kind != -1 {
                return false;
            }
            if !parse_bordertext_pos(wp, o.footer_pos, 1, c, e) {
                return false;
            }
        } else if has(o, FOOTER_POS) {
            required(e, c"'footer' requires 'footer_pos'");
            return false;
        }
        if has(o, BORDER) {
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
            let border =
                *(*(*(&raw const reovim_grid_host).cast::<GridHost>()).options()).window_border();
            if *border != 0
                && (wp.is_null() || !read::<bool>(wp, crate::value::window::WIN_FLOATING))
                && !parse_winborder(c, border, e)
            {
                return false;
            }
        }
        if has(o, STYLE) {
            let style = helpers::bytes(o.style.data);
            if style.is_empty() {
                c.style = 0;
            } else if style.eq_ignore_ascii_case(b"minimal") {
                c.style = 1;
            } else {
                invalid(e, c"style", o.style.data);
                return false;
            }
        }
        if has(o, NOAUTOCMD) {
            if !wp.is_null() && o.noautocmd != c.noautocmd {
                fail(e, 1, b"'noautocmd' cannot be changed on existing window");
                return false;
            }
            c.noautocmd = o.noautocmd;
        }
        if has(o, FIXED) {
            c.fixed = o.fixed;
        }
        if has(o, HIDE) {
            c.hide = o.hide;
        }
        if has(o, CMDLINE) {
            c.cmdline_offset = o.cmdline_offset as i32;
        }
        true
    }
}
unsafe fn split_dir(win: *mut c_void) -> i32 {
    unsafe {
        let frame = read::<*mut c_void>(win, crate::value::window::WIN_FRAME);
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
unsafe fn split_flags(split: i32, toplevel: bool) -> i32 {
    let horizontal = split == 2 || split == 3;
    let before = split == 2 || split == 0;
    [4i32, 2, 8, 16, 128, 64][usize::from(!horizontal)]
        | [4i32, 2, 8, 16, 128, 64][if toplevel {
            if before { 2 } else { 3 }
        } else if before {
            4
        } else {
            5
        }]
}
unsafe fn output_bordertext(out: *mut Options, c: *mut Config, kind: i32, a: *mut Arena) {
    unsafe {
        let c = &*c;
        let (chunks, align) = if kind == 0 {
            (c.title_chunks, c.title_pos)
        } else {
            (c.footer_chunks, c.footer_pos)
        };
        let text = Object {
            kind: 5,
            data: ApiData {
                array: extmark::reovim_api_virt_text_to_array(chunks, true, a),
            },
        };
        let pos = helpers::borrowed(
            [c"left", c"center", c"right"][align as usize]
                .as_ptr()
                .cast(),
        );
        if kind == 0 {
            (*out).title = text;
            (*out).title_pos = pos;
            (*out).present |= KEY_BITS[TITLE] | KEY_BITS[TITLE_POS];
        } else {
            (*out).footer = text;
            (*out).footer_pos = pos;
            (*out).present |= KEY_BITS[FOOTER] | KEY_BITS[FOOTER_POS];
        }
    }
}
unsafe fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
unsafe fn get_config(id: i32, a: *mut Arena, e: *mut Error) -> Options {
    unsafe {
        let mut out: Options = mem::zeroed();
        let p = helpers::reovim_api_find_window_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            id,
            e,
        );
        if p.is_null() {
            return out;
        }
        let c = field::<Config>(p, crate::value::window::WIN_CONFIG);
        let cfg = &*c;
        out.focusable = cfg.focusable;
        out.external = cfg.external;
        out.hide = cfg.hide;
        out.mouse = cfg.mouse;
        out.style = helpers::borrowed([c"", c"minimal"][cfg.style as usize].as_ptr().cast());
        for key in [FOCUSABLE, EXTERNAL, HIDE, MOUSE, STYLE] {
            out.present |= KEY_BITS[key];
        }
        let floating = read::<bool>(p, crate::value::window::WIN_FLOATING);
        if floating {
            out.width = cfg.width as i64;
            out.height = cfg.height as i64;
            out.present |= KEY_BITS[WIDTH] | KEY_BITS[HEIGHT];
            if !cfg.external {
                if cfg.relative == 1 {
                    out.win = cfg.window;
                    out.present |= KEY_BITS[WIN];
                    if cfg.bufpos.line >= 0 {
                        out.bufpos = helpers::reovim_api_arena_array(
                            &raw const crate::api::helpers::reovim_api_helpers_host,
                            a,
                            2,
                        );
                        out.bufpos.items.write(integer(cfg.bufpos.line as i64));
                        out.bufpos
                            .items
                            .add(1)
                            .write(integer(cfg.bufpos.col as i64));
                        out.bufpos.size = 2;
                        out.present |= KEY_BITS[BUFPOS];
                    }
                }
                out.anchor = helpers::borrowed(
                    [c"NW", c"NE", c"SW", c"SE"][cfg.anchor as usize]
                        .as_ptr()
                        .cast(),
                );
                out.row = cfg.row;
                out.col = cfg.col;
                out.zindex = cfg.zindex as i64;
                for key in [ANCHOR, ROW, COL, ZINDEX] {
                    out.present |= KEY_BITS[key];
                }
            }
            if cfg.border {
                let mut border = helpers::reovim_api_arena_array(
                    &raw const crate::api::helpers::reovim_api_helpers_host,
                    a,
                    8,
                );
                for (i, &hl_id) in cfg.border_hl_ids.iter().enumerate() {
                    let s =
                        helpers::reovim_api_cstrn_as_string((*c).border_chars[i].as_mut_ptr(), 32);
                    let name = crate::highlight_group::boundary::reovim_group_syn_id2name(hl_id);
                    let object = if *name != 0 {
                        let mut pair = helpers::reovim_api_arena_array(
                            &raw const crate::api::helpers::reovim_api_helpers_host,
                            a,
                            2,
                        );
                        pair.items.write(Object {
                            kind: 4,
                            data: ApiData { string: s },
                        });
                        pair.items.add(1).write(Object {
                            kind: 4,
                            data: ApiData {
                                string: helpers::borrowed(name),
                            },
                        });
                        pair.size = 2;
                        Object {
                            kind: 5,
                            data: ApiData { array: pair },
                        }
                    } else {
                        Object {
                            kind: 4,
                            data: ApiData { string: s },
                        }
                    };
                    border.items.add(border.size).write(object);
                    border.size += 1;
                }
                out.border = Object {
                    kind: 5,
                    data: ApiData { array: border },
                };
                if cfg.title {
                    output_bordertext(&mut out, c, 0, a)
                }
                if cfg.footer {
                    output_bordertext(&mut out, c, 1, a)
                }
            } else {
                out.border = Object {
                    kind: 4,
                    data: ApiData {
                        string: helpers::borrowed(c"none".as_ptr().cast()),
                    },
                };
            }
            out.present |= KEY_BITS[BORDER];
        } else if !cfg.external {
            out.width = read::<i32>(p, crate::value::window::WIN_WIDTH) as i64;
            out.height = read::<i32>(p, crate::value::window::WIN_HEIGHT) as i64;
            out.split = helpers::borrowed(
                [c"left", c"right", c"above", c"below"][split_dir(p) as usize]
                    .as_ptr()
                    .cast(),
            );
            out.present |= KEY_BITS[WIDTH] | KEY_BITS[HEIGHT] | KEY_BITS[SPLIT];
        }
        out.relative = helpers::borrowed(
            if floating && !cfg.external {
                [
                    c"editor",
                    c"win",
                    c"cursor",
                    c"mouse",
                    c"tabline",
                    c"laststatus",
                ][cfg.relative as usize]
            } else {
                c""
            }
            .as_ptr()
            .cast(),
        );
        out.present |= KEY_BITS[RELATIVE];
        if cfg.cmdline_offset < i32::MAX {
            out.cmdline_offset = cfg.cmdline_offset as i64;
            out.present |= KEY_BITS[CMDLINE];
        }
        out
    }
}
unsafe fn can_move(win: *mut c_void, tp: *mut c_void, e: *mut Error) -> bool {
    unsafe {
        let w = windows();
        let native_tab = if tp == *w.current_tab() {
            ptr::null_mut()
        } else {
            tp
        };
        if window::reovim_one_window(
            win,
            native_tab,
            (&raw const crate::api::window::reovim_window_host).cast(),
        ) {
            fail(e, 0, b"Cannot move last non-floating window");
            return false;
        }
        if read::<bool>(win, crate::value::window::WIN_LOCKED) {
            fail(e, 0, b"Cannot move window to another tabpage whilst in use");
            return false;
        }
        if window::reovim_window_layout_locked_err(
            crate::value::window::COMMAND_SIZE,
            e.cast(),
            (&raw const crate::api::window::reovim_window_host).cast(),
        ) {
            return false;
        }
        let lifecycle = crate::command::ex_docmd_retired::normal_native::lifecycle();
        if *(&raw const crate::startup::globals_retired::textlock).cast::<i32>() != 0
            || crate::command::lifecycle::reovim_cmd_expression_locked(lifecycle)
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
        if win == *w.command_win() || win == *w.cmdwin_old_win() {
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
    unsafe {
        let w = windows();
        let native_tab = if tp == *w.current_tab() {
            ptr::null_mut()
        } else {
            tp
        };
        if read::<bool>(win, crate::value::window::WIN_FLOATING) {
            window::reovim_win_float_find_altwin(
                win,
                native_tab,
                (&raw const crate::api::window::reovim_window_host).cast(),
            )
        } else {
            let mut direction = 0;
            window::reovim_winframe_find_altwin(
                win,
                &mut direction,
                native_tab,
                ptr::null_mut(),
                (&raw const crate::api::window::reovim_window_host).cast(),
            )
        }
    }
}
unsafe fn new_float(win: *mut c_void, c: &Config, e: *mut Error) -> *mut c_void {
    unsafe {
        let mut snapshot = *c;
        window::reovim_win_new_float(
            win,
            false,
            ptr::addr_of_mut!(snapshot).cast(),
            e.cast(),
            (&raw const crate::api::window::reovim_window_host).cast(),
        )
    }
}
unsafe fn configure_float(win: *mut c_void, c: &Config) {
    unsafe {
        let mut snapshot = *c;
        window::reovim_win_config_float(
            win,
            ptr::addr_of_mut!(snapshot).cast(),
            (&raw const crate::api::window::reovim_window_host).cast(),
        )
    }
}
unsafe fn minimal_style(win: *mut c_void) {
    unsafe {
        let _w = windows();
        window::reovim_win_set_minimal_style(
            win,
            (&raw const crate::api::window::reovim_window_host).cast(),
        );
        crate::value::window::eval_retired::reovim_buffer_didset_options(win, true);
        crate::cursor::viewport::reovim_changed_window_setting(
            win,
            (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
        );
    }
}
unsafe fn open_window(bid: i32, enter: bool, o: *const Options, e: *mut Error) -> i32 {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            bid,
            e,
        );
        if b.is_null() {
            return 0;
        }
        let w = windows();
        if (*w.cmdwin_type() != 0 && enter) || b == *w.cmdwin_buffer() {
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
        let result = open_window_inner(b, enter, &*o, &mut c, e);
        if c.noautocmd {
            crate::value::window::eval_retired::reovim_window_block(false)
        }
        result
    }
}
unsafe fn open_window_inner(
    b: *mut c_void,
    enter: bool,
    o: &Options,
    c: &mut Config,
    e: *mut Error,
) -> i32 {
    unsafe {
        let w = windows();
        let split = has(o, SPLIT) || has(o, VERTICAL);
        let mut tp = *w.current_tab();
        let mut parent = if o.win == 0 {
            *w.current_win()
        } else {
            ptr::null_mut()
        };
        if o.win > 0 {
            parent = helpers::reovim_api_find_window_by_handle(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                c.window,
                e,
            );
            if parent.is_null() {
                return 0;
            }
            if split && read::<bool>(parent, crate::value::window::WIN_FLOATING) {
                fail(e, 0, b"Cannot split a floating window");
                return 0;
            }
            tp = window::reovim_win_find_tabpage(
                parent,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
        let win = if split {
            if !window::reovim_check_split_disallowed_err(
                if parent.is_null() {
                    *w.current_win()
                } else {
                    parent
                },
                e.cast(),
                (&raw const crate::api::window::reovim_window_host).cast(),
            ) {
                return 0;
            }
            if has(o, VERTICAL) && !has(o, SPLIT) {
                c.split = if o.vertical {
                    if *w.split_right() != 0 { 1 } else { 0 }
                } else if *w.split_below() != 0 {
                    3
                } else {
                    2
                };
            }
            let flags = split_flags(c.split, parent.is_null()) | 512i32;
            let vertical = flags & [4i32, 2, 8, 16, 128, 64][1] != 0;
            let size = if vertical { c.width } else { c.height };
            let mut saved = mem::zeroed();
            helpers::reovim_api_try_enter(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                &mut saved,
            );
            let created = if parent.is_null() || parent == *w.current_win() {
                window::reovim_win_split_ins(
                    size,
                    flags,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    (&raw const crate::api::window::reovim_window_host).cast(),
                )
            } else {
                let mut switched = mem::zeroed();
                let result = window::reovim_switch_win(
                    &mut switched,
                    parent,
                    tp,
                    true,
                    (&raw const crate::api::window::reovim_window_host).cast(),
                );
                debug_assert_eq!(result, 1);
                let created = window::reovim_win_split_ins(
                    size,
                    flags,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    (&raw const crate::api::window::reovim_window_host).cast(),
                );
                window::reovim_restore_win(
                    &mut switched,
                    true,
                    (&raw const crate::api::window::reovim_window_host).cast(),
                );
                created
            };
            helpers::reovim_api_try_leave(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                &saved,
                e,
            );
            if !created.is_null() {
                *field::<Config>(created, crate::value::window::WIN_CONFIG) = *c;
                if size > 0 {
                    if vertical && read::<i32>(created, crate::value::window::WIN_WIDTH) != size {
                        window::reovim_win_setwidth_win(
                            size,
                            created,
                            (&raw const crate::api::window::reovim_window_host).cast(),
                        );
                    } else if !vertical
                        && read::<i32>(created, crate::value::window::WIN_HEIGHT) != size
                    {
                        window::reovim_win_setheight_win(
                            size,
                            created,
                            (&raw const crate::api::window::reovim_window_host).cast(),
                        );
                    }
                }
            }
            created
        } else {
            if read::<i32>(
                read(*w.current_win(), crate::value::window::WIN_BUFFER),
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
            *(&raw mut crate::startup::globals_retired::cmdline_win).cast::<*mut c_void>() = win;
        }
        let mut reference = mem::MaybeUninit::<window::BufferRef>::uninit();
        crate::storage::buffer::reovim_buffer_reference(
            reference.as_mut_ptr().cast(),
            b,
            (&raw const crate::storage::buffer_retired::reovim_storage_buffer_host)
                .cast::<crate::storage::buffer::Host>(),
        );
        if !c.noautocmd {
            let mut switched = mem::zeroed();
            let result = window::reovim_switch_win_noblock(
                &mut switched,
                win,
                tp,
                true,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
            debug_assert_eq!(result, 1);
            if crate::value::window::eval_retired::reovim_buffer_apply_event(
                crate::value::window::EVENT_WINNEW,
                ptr::null_mut(),
                *w.current_buf(),
            ) {
                tp = window::reovim_win_find_tabpage(
                    win,
                    (&raw const crate::api::window::reovim_window_host).cast(),
                );
            }
            window::reovim_restore_win_noblock(
                &mut switched,
                true,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
        if !tp.is_null() && enter {
            window::reovim_goto_tabpage_win(
                tp,
                win,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
            tp = window::reovim_win_find_tabpage(
                win,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
        if !tp.is_null()
            && window::reovim_bufref_valid(
                reference.as_mut_ptr(),
                (&raw const crate::api::window::reovim_window_host).cast(),
            )
            && b != read::<*mut c_void>(win, crate::value::window::WIN_BUFFER)
        {
            let block = *w.current_win() != win && !c.noautocmd;
            if block {
                *w.buffer_no_enter() += 1;
                *w.buffer_no_leave() += 1
            }
            window::reovim_win_set_buf(
                win,
                b,
                e.cast(),
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
            if !c.noautocmd {
                tp = window::reovim_win_find_tabpage(
                    win,
                    (&raw const crate::api::window::reovim_window_host).cast(),
                );
            }
            if block {
                *w.buffer_no_enter() -= 1;
                *w.buffer_no_leave() -= 1
            }
        }
        if tp.is_null() {
            helpers::reovim_api_api_clear_error(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                e,
            );
            fail(e, 0, b"Window was closed immediately");
            return 0;
        }
        if c.style == 1 {
            minimal_style(win)
        }
        read(win, crate::value::window::WIN_HANDLE)
    }
}
unsafe fn set_config(id: i32, o: *const Options, e: *mut Error) {
    unsafe {
        let win = helpers::reovim_api_find_window_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            id,
            e,
        );
        if win.is_null() {
            return;
        }
        let o = &*o;
        let was_split = !read::<bool>(win, crate::value::window::WIN_FLOATING);
        let mut c = read::<Config>(win, crate::value::window::WIN_CONFIG);
        let old_style = c.style;
        let split = o.relative.size == 0
            && !(has(o, EXTERNAL) && o.external)
            && (has(o, SPLIT) || has(o, VERTICAL) || was_split);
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
        if c.style == 1 && old_style != c.style {
            minimal_style(win)
        }
        if c.cmdline_offset < i32::MAX {
            *(&raw mut crate::startup::globals_retired::cmdline_win).cast::<*mut c_void>() = win;
        } else if win
            == *(&raw const crate::startup::globals_retired::cmdline_win).cast::<*mut c_void>()
            && c.cmdline_offset == i32::MAX
        {
            *(&raw mut crate::startup::globals_retired::cmdline_win).cast::<*mut c_void>() =
                ptr::null_mut();
        }
    }
}
unsafe fn restore_current(win: *mut c_void, moving: bool) {
    unsafe {
        let w = windows();
        if moving
            && window::reovim_tabpage_win_valid(
                *w.current_tab(),
                win,
                (&raw const crate::api::window::reovim_window_host).cast(),
            )
        {
            window::reovim_win_goto(
                win,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
    }
}
unsafe fn config_float(win: *mut c_void, o: &Options, c: &Config, e: *mut Error) -> bool {
    unsafe {
        let w = windows();
        let mut tp = window::reovim_win_find_tabpage(
            win,
            (&raw const crate::api::window::reovim_window_host).cast(),
        );
        let mut parent = win;
        let mut parent_tp = tp;
        if has(o, WIN) {
            parent = helpers::reovim_api_find_window_by_handle(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                c.window,
                e,
            );
            if parent.is_null() {
                return false;
            }
            parent_tp = window::reovim_win_find_tabpage(
                parent,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
        let mut moving = false;
        let mut alt = ptr::null_mut();
        if tp != parent_tp {
            if !can_move(win, tp, e) {
                return false;
            }
            alt = find_altwin(win, tp);
            debug_assert!(!alt.is_null());
            if *w.current_win() == win {
                moving = true;
                window::reovim_win_goto(
                    alt,
                    (&raw const crate::api::window::reovim_window_host).cast(),
                );
                if *w.current_win() == win {
                    let message = format!(
                        "Failed to switch away from window {}",
                        read::<i32>(win, crate::value::window::WIN_HANDLE)
                    );
                    fail(e, 0, message.as_bytes());
                    return false;
                }
                tp = window::reovim_win_find_tabpage(
                    win,
                    (&raw const crate::api::window::reovim_window_host).cast(),
                );
                parent_tp = window::reovim_win_find_tabpage(
                    parent,
                    (&raw const crate::api::window::reovim_window_host).cast(),
                );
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
        if !read::<bool>(win, crate::value::window::WIN_FLOATING) {
            if new_float(win, c, e).is_null() {
                restore_current(win, moving);
                return false;
            }
            crate::screen::reovim_redraw_later(
                win,
                40i32,
                (&raw const crate::api::window::reovim_screen_host).cast(),
            );
        }
        if tp != parent_tp {
            window::reovim_win_remove(
                win,
                if tp == *w.current_tab() {
                    ptr::null_mut()
                } else {
                    tp
                },
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
            let append_tp = if parent_tp == *w.current_tab() {
                ptr::null_mut()
            } else {
                parent_tp
            };
            let last = window::reovim_lastwin_nofloating(
                append_tp,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
            window::reovim_win_append(
                last,
                win,
                append_tp,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
            if tp != *w.current_tab()
                && read::<*mut c_void>(tp, crate::value::window::TAB_CURRENT) == win
            {
                *field::<*mut c_void>(tp, crate::value::window::TAB_CURRENT) = alt;
            }
            compositor::reovim_ui_comp_remove_grid(
                field(win, crate::value::window::WIN_GRID),
                crate::host_tables::compositor(),
            );
            crate::screen::reovim_redraw_later(
                win,
                40i32,
                (&raw const crate::api::window::reovim_screen_host).cast(),
            );
            crate::screen::reovim_set_must_redraw(
                40i32,
                (&raw const crate::api::window::reovim_screen_host).cast(),
            );
        }
        configure_float(win, c);
        true
    }
}
unsafe fn resize_split(win: *mut c_void, o: &Options, c: *mut Config, was_split: bool) -> bool {
    unsafe {
        if has(o, WIDTH) {
            window::reovim_win_setwidth_win(
                (*c).width,
                win,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
        if has(o, HEIGHT) {
            window::reovim_win_setheight_win(
                (*c).height,
                win,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
        if !was_split {
            window::reovim_clear_float_config(
                c.cast(),
                false,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
        window::reovim_merge_win_config(
            field(win, crate::value::window::WIN_CONFIG),
            c.cast(),
            (&raw const crate::api::window::reovim_window_host).cast(),
        );
        true
    }
}
unsafe fn config_split(win: *mut c_void, o: &Options, c: *mut Config, e: *mut Error) -> bool {
    unsafe {
        let w = windows();
        let was_split = !read::<bool>(win, crate::value::window::WIN_FLOATING);
        let has_split = has(o, SPLIT);
        let vertical = has(o, VERTICAL);
        let old = split_dir(win);
        if vertical && !has_split {
            (*c).split = if o.vertical {
                if old == 1 || *w.split_right() != 0 {
                    1
                } else {
                    0
                }
            } else if old == 3 || *w.split_below() != 0 {
                3
            } else {
                2
            };
        }
        if (!vertical && !has_split) || (was_split && !has(o, WIN) && old == (*c).split) {
            return resize_split(win, o, c, was_split);
        }
        let mut parent = ptr::null_mut();
        let mut parent_tp = ptr::null_mut();
        if o.win == 0 {
            parent = *w.current_win();
            parent_tp = *w.current_tab();
        } else if o.win > 0 {
            parent = helpers::reovim_api_find_window_by_handle(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                (*c).window,
                e,
            );
            if parent.is_null() {
                return false;
            }
            parent_tp = window::reovim_win_find_tabpage(
                parent,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
        let mut tp = window::reovim_win_find_tabpage(
            win,
            (&raw const crate::api::window::reovim_window_host).cast(),
        );
        if !parent.is_null() {
            if read::<bool>(parent, crate::value::window::WIN_FLOATING) {
                fail(e, 0, b"Cannot split a floating window");
                return false;
            }
            if tp != parent_tp && !can_move(win, tp, e) {
                return false;
            }
        }
        if !window::reovim_check_split_disallowed_err(
            win,
            e.cast(),
            (&raw const crate::api::window::reovim_window_host).cast(),
        ) {
            return false;
        }
        let moving = win == *w.current_win() && !parent.is_null() && tp != parent_tp;
        if moving {
            let alt = find_altwin(win, tp);
            debug_assert!(!alt.is_null());
            window::reovim_win_goto(
                alt,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
            if *w.current_win() == win {
                let message = format!(
                    "Failed to switch away from window {}",
                    read::<i32>(win, crate::value::window::WIN_HANDLE)
                );
                fail(e, 0, message.as_bytes());
                return false;
            }
            tp = window::reovim_win_find_tabpage(
                win,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
            if tp.is_null()
                || !window::reovim_win_valid_any_tab(
                    parent,
                    (&raw const crate::api::window::reovim_window_host).cast(),
                )
            {
                fail(e, 0, b"Windows to split were closed");
                restore_current(win, moving);
                return false;
            }
            if was_split == read::<bool>(win, crate::value::window::WIN_FLOATING)
                || read::<bool>(parent, crate::value::window::WIN_FLOATING)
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
            let frame = read::<*mut c_void>(win, crate::value::window::WIN_FRAME);
            let frame_parent = read::<*mut c_void>(frame, crate::value::window::FRAME_PARENT);
            if frame_parent.is_null() {
                fail(e, 0, b"Cannot move last non-floating window");
                restore_current(win, moving);
                return false;
            }
            let native_tp = if tp == *w.current_tab() {
                ptr::null_mut()
            } else {
                tp
            };
            if !parent.is_null()
                && read::<i32>(parent, crate::value::window::WIN_HANDLE)
                    == read::<i32>(win, crate::value::window::WIN_HANDLE)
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
                    alt = window::reovim_winframe_remove(
                        win,
                        &mut direction,
                        native_tp,
                        &mut unflat,
                        (&raw const crate::api::window::reovim_window_host).cast(),
                    );
                } else if frames == 2 {
                    alt = window::reovim_winframe_remove(
                        win,
                        &mut direction,
                        native_tp,
                        &mut unflat,
                        (&raw const crate::api::window::reovim_window_host).cast(),
                    );
                    neighbor = alt;
                } else {
                    fail(e, 0, b"Cannot split window into itself");
                    restore_current(win, moving);
                    return false;
                }
                parent = neighbor;
            } else {
                alt = window::reovim_winframe_remove(
                    win,
                    &mut direction,
                    native_tp,
                    &mut unflat,
                    (&raw const crate::api::window::reovim_window_host).cast(),
                );
            }
        } else {
            alt = window::reovim_win_float_find_altwin(
                win,
                if tp == *w.current_tab() {
                    ptr::null_mut()
                } else {
                    tp
                },
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
        window::reovim_win_remove(
            win,
            if tp == *w.current_tab() {
                ptr::null_mut()
            } else {
                tp
            },
            (&raw const crate::api::window::reovim_window_host).cast(),
        );
        if tp == *w.current_tab() {
            window::reovim_last_status(
                false,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
            window::reovim_win_comp_pos((&raw const crate::api::window::reovim_window_host).cast());
        }
        let flags = split_flags((*c).split, parent.is_null()) | 512i32;
        parent_tp = if parent.is_null() {
            *w.current_tab()
        } else {
            window::reovim_win_find_tabpage(
                parent,
                (&raw const crate::api::window::reovim_window_host).cast(),
            )
        };
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &mut saved,
        );
        let need_switch = !parent.is_null() && parent != *w.current_win();
        let mut switched = mem::zeroed();
        if need_switch {
            let result = window::reovim_switch_win(
                &mut switched,
                parent,
                parent_tp,
                true,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
            debug_assert_eq!(result, 1);
        }
        let success = !window::reovim_win_split_ins(
            0,
            flags,
            win,
            0,
            unflat,
            (&raw const crate::api::window::reovim_window_host).cast(),
        )
        .is_null();
        if !success {
            window::reovim_win_append(
                read(win, crate::value::window::WIN_PREV),
                win,
                if tp == *w.current_tab() {
                    ptr::null_mut()
                } else {
                    tp
                },
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
        if need_switch {
            window::reovim_restore_win(
                &mut switched,
                true,
                (&raw const crate::api::window::reovim_window_host).cast(),
            );
        }
        helpers::reovim_api_try_leave(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &saved,
            e,
        );
        if !success {
            if was_split {
                window::reovim_winframe_restore(
                    win,
                    direction,
                    unflat,
                    (&raw const crate::api::window::reovim_window_host).cast(),
                );
            }
            if (*e).kind == -1 {
                let message = format!(
                    "Failed to move window {} into split",
                    read::<i32>(win, crate::value::window::WIN_HANDLE)
                );
                fail(e, 0, message.as_bytes());
            }
            restore_current(win, moving);
            return false;
        }
        if tp != parent_tp && read::<*mut c_void>(tp, crate::value::window::TAB_CURRENT) == win {
            *field::<*mut c_void>(tp, crate::value::window::TAB_CURRENT) = alt;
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
pub(crate) use crate::grid::retired::reovim_grid_host;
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

const KEY_BITS: [u64; 24] = [
    super::keydict_masks::win_config::BIT_EXTERNAL,
    super::keydict_masks::win_config::BIT_FIXED,
    super::keydict_masks::win_config::BIT_FOCUSABLE,
    super::keydict_masks::win_config::BIT_FOOTER,
    super::keydict_masks::win_config::BIT_FOOTER_POS,
    super::keydict_masks::win_config::BIT_HIDE,
    super::keydict_masks::win_config::BIT_HEIGHT,
    super::keydict_masks::win_config::BIT_MOUSE,
    super::keydict_masks::win_config::BIT_RELATIVE,
    super::keydict_masks::win_config::BIT_ROW,
    super::keydict_masks::win_config::BIT_STYLE,
    super::keydict_masks::win_config::BIT_NOAUTOCMD,
    super::keydict_masks::win_config::BIT_VERTICAL,
    super::keydict_masks::win_config::BIT_WIN,
    super::keydict_masks::win_config::BIT_WIDTH,
    super::keydict_masks::win_config::BIT_ZINDEX,
    super::keydict_masks::win_config::BIT_ANCHOR,
    super::keydict_masks::win_config::BIT_BORDER,
    super::keydict_masks::win_config::BIT_BUFPOS,
    super::keydict_masks::win_config::BIT_COL,
    super::keydict_masks::win_config::BIT_SPLIT,
    super::keydict_masks::win_config::BIT_TITLE,
    super::keydict_masks::win_config::BIT_TITLE_POS,
    super::keydict_masks::win_config::BIT__CMDLINE_OFFSET,
];
#[allow(non_upper_case_globals)]
pub static reovim_api_win_config_host: u8 = 0;
