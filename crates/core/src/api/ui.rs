#![allow(unused_variables)]
//! Remote redraw serialization owns event grouping and buffer lifetime in Rust.
#![allow(clippy::too_many_arguments)]
use super::helpers;
use crate::foundations::garray_retired::reovim_array_host;
use crate::grid::retired::reovim_grid_host;
use crate::highlight::core::retired::reovim_highlight_core_host;
use crate::{
    allocation::{self, Arena},
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiObject as Object, ApiPair as Pair,
        ApiString as String,
    },
    event::{packer, rpc_channel, wstream},
    grid::controller as grid,
    highlight::{HlAttrs, core as highlight},
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
#[repr(C)]
pub struct RemoteUi {
    pub rgb: bool,
    pub override_capabilities: bool,
    pub composed: bool,
    pub extensions: [bool; 10],
    pub width: i32,
    pub height: i32,
    pub popup_lines: i32,
    pub popup_position: bool,
    pub popup_row: f64,
    pub popup_col: f64,
    pub popup_height: f64,
    pub popup_width: f64,
    pub term_name: *mut u8,
    pub term_background: *mut u8,
    pub term_colors: i32,
    pub stdin_tty: bool,
    pub stdout_tty: bool,
    pub channel: u64,
    pub packer: packer::Buffer,
    pub current_event: *const u8,
    pub events_pos: *mut u8,
    pub calls_pos: *mut u8,
    pub events: u32,
    pub calls: u32,
    pub flushed_events: bool,
    pub incomplete_event: bool,
    pub pending_cells: usize,
    pub highlight: i32,
    pub cursor_row: i64,
    pub cursor_col: i64,
    pub client_row: i64,
    pub client_col: i64,
    pub wildmenu_active: bool,
    /// rvi client option `rvi_ascii_runs`: send ASCII runs as one `grid_line` element.
    /// Appended last so `crate::ui::RemoteUi` stays a layout prefix.
    pub ascii_runs: bool,
}
pub type Host = u8;
/// Retired `api/ui.c` file-scope `static PMap(uint64_t) connected_uis = MAP_INIT;`.
static mut CONNECTED_UIS: crate::maps::Map = unsafe { mem::zeroed() };
use crate::ffi::libc_ext::strcmp;

use crate::autocmd::retired::do_autocmd_focusgained;
pub(crate) use crate::autocmd::retired::may_trigger_vim_suspend_resume;
use crate::value::mbyte::retired::reovim_unicode_property;
// `UI_BUF_SIZE` (`ARENA_BLOCK_SIZE`), `EVENT_BUF_SIZE`, `MAX_SCHAR_SIZE`, `NO_SCREEN`, `CHAN_STDIO`.
const UI_BUF_SIZE: usize = 4096;
const EVENT_BUF_SIZE: usize = 256;
const MAX_SCHAR_SIZE: usize = 32;
const NO_SCREEN: i32 = 2;
const CHAN_STDIO: u64 = 1;
/// Retired `api/ui.c` `const ReovimApiUiHost reovim_api_ui_host`.
#[allow(non_upper_case_globals)]
pub static reovim_api_ui_host: Host = 0;
#[inline]
unsafe fn byte(buf: *mut *mut u8, n: u8) {
    unsafe {
        **buf = n;
        *buf = (*buf).add(1)
    }
}
#[inline]
unsafe fn word(buf: *mut *mut u8, n: u32) {
    unsafe {
        ptr::copy_nonoverlapping((n as u16).to_be_bytes().as_ptr(), *buf, 2);
        *buf = (*buf).add(2)
    }
}
#[inline]
unsafe fn array(buf: *mut *mut u8, n: u32) {
    unsafe {
        if n < 16 {
            byte(buf, 0x90 | n as u8);
        } else if n < 65536 {
            byte(buf, 0xdc);
            word(buf, n);
        } else {
            byte(buf, 0xdd);
            ptr::copy_nonoverlapping(n.to_be_bytes().as_ptr(), *buf, 4);
            *buf = (*buf).add(4);
        }
    }
}
#[inline]
unsafe fn uint(buf: *mut *mut u8, n: u32) {
    unsafe { packer::uint(buf, n) }
}
#[inline]
unsafe fn boolean(buf: *mut *mut u8, n: bool) {
    unsafe { byte(buf, if n { 0xc3 } else { 0xc2 }) }
}
unsafe fn dynamic(_h: &Host, buf: *mut *mut u8) -> *mut u8 {
    unsafe {
        byte(buf, 0xdc);
        let pos = *buf;
        word(buf, 0xffef);
        pos
    }
}
unsafe fn small(_h: &Host, buf: *mut *mut u8, p: *const u8, n: usize) {
    unsafe {
        debug_assert!(n < 32);
        byte(buf, 0xa0 | n as u8);
        if n > 0 {
            ptr::copy_nonoverlapping(p, *buf, n);
        }
        *buf = (*buf).add(n)
    }
}
fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
fn object_array(a: Array) -> Object {
    Object {
        kind: 5,
        data: ApiData { array: a },
    }
}
fn object_dict(d: Dict) -> Object {
    Object {
        kind: 6,
        data: ApiData { dict: d },
    }
}
fn object_string(s: String) -> Object {
    Object {
        kind: 4,
        data: ApiData { string: s },
    }
}
unsafe fn borrowed(p: *const u8) -> String {
    unsafe { helpers::reovim_api_cstr_as_string(p) }
}
#[inline]
fn borrowed_array(values: &mut [Object]) -> Array {
    Array {
        size: values.len(),
        capacity: values.len(),
        items: values.as_mut_ptr(),
    }
}
unsafe fn put(d: &mut Dict, key: &CStr, value: Object) {
    unsafe {
        d.items.add(d.size).write(Pair {
            key: String {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            value,
        });
        d.size += 1
    }
}
unsafe fn position(ui: *const RemoteUi) -> usize {
    unsafe { (*ui).packer.cursor.offset_from((*ui).packer.start) as usize }
}
unsafe fn destroy(_h: &Host, ui: *mut RemoteUi) {
    unsafe {
        let a = crate::api::helpers::helpers_hf::allocation();
        allocation::reovim_xfree((*ui).packer.start.cast(), a);
        allocation::reovim_xfree((*ui).term_name.cast(), a);
        (*ui).term_name = ptr::null_mut();
        allocation::reovim_xfree(ui.cast(), a)
    }
}
unsafe fn finish_event(_h: &Host, ui: *mut RemoteUi) {
    unsafe {
        if !(*ui).current_event.is_null() {
            word(ptr::addr_of_mut!((*ui).calls_pos), 1 + (*ui).calls);
            (*ui).current_event = ptr::null();
            (*ui).calls_pos = ptr::null_mut();
            (*ui).calls = 0;
        }
    }
}
unsafe fn alloc(_h: &Host, ui: *mut RemoteUi) {
    unsafe {
        let block = allocation::reovim_alloc_block(crate::api::helpers::helpers_hf::allocation())
            .cast::<u8>();
        (*ui).packer.start = block;
        (*ui).packer.cursor = block;
        (*ui).packer.end = block.add(UI_BUF_SIZE);
    }
}
// Deferred stream callback has no context argument; use the canonical Native allocation owner.
/// # Safety
/// Block is transferred by the canonical stream and belongs to the Native allocation owner.
pub unsafe extern "C" fn reovim_api_ui_release_block(block: *mut c_void) {
    unsafe { allocation::reovim_free_block(block, crate::api::helpers::helpers_hf::allocation()) }
}
unsafe fn flush_buffer(h: &Host, ui: *mut RemoteUi, incomplete: bool) {
    unsafe {
        if (*ui).packer.start.is_null() {
            return;
        }
        let size = position(ui);
        if size == 0 {
            return;
        }
        (*ui).incomplete_event = incomplete;
        finish_event(h, ui);
        if !(*ui).events_pos.is_null() {
            word(ptr::addr_of_mut!((*ui).events_pos), (*ui).events);
            (*ui).events = 0;
            (*ui).events_pos = ptr::null_mut();
        }
        let buffer = wstream::reovim_event_wstream_wstream_new_buffer(
            (*ui).packer.start.cast(),
            size,
            1,
            Some(reovim_api_ui_release_block),
            crate::event::rpc_channel::retired::reovim_rpc_channel_host.wstream(),
        );
        rpc_channel::reovim_rpc_channel_rpc_write_raw(
            (*ui).channel,
            buffer,
            (&raw const crate::event::rpc_channel::retired::reovim_rpc_channel_host),
        );
        (*ui).packer.start = ptr::null_mut();
        (*ui).packer.cursor = ptr::null_mut();
        (*ui).flushed_events = true;
        (*ui).pending_cells = 0;
    }
}
unsafe fn prepare(h: &Host, ui: *mut RemoteUi, name: *const u8) {
    unsafe {
        if !(*ui).packer.start.is_null()
            && (position(ui) > UI_BUF_SIZE - EVENT_BUF_SIZE || (*ui).pending_cells >= 500)
        {
            flush_buffer(h, ui, false);
        }
        if (*ui).packer.start.is_null() {
            alloc(h, ui);
        }
        if (*ui).current_event.is_null()
            || ((*ui).current_event != name && strcmp((*ui).current_event, name) != 0)
        {
            let buf = ptr::addr_of_mut!((*ui).packer.cursor);
            if (*ui).events_pos.is_null() {
                array(buf, 3);
                uint(buf, 2);
                small(h, buf, c"redraw".as_ptr().cast(), 6);
                (*ui).events_pos = dynamic(h, buf);
                debug_assert!((*ui).current_event.is_null());
            }
            finish_event(h, ui);
            (*ui).current_event = name;
            (*ui).calls_pos = dynamic(h, buf);
            small(h, buf, name, CStr::from_ptr(name.cast()).to_bytes().len());
            (*ui).events += 1;
            (*ui).calls = 1;
        } else {
            (*ui).calls += 1;
        }
    }
}
unsafe fn push(h: &Host, ui: *mut RemoteUi, name: *const u8, args: Array) {
    unsafe {
        prepare(h, ui, name);
        packer::reovim_rpc_mpack_object_array(
            args,
            ptr::addr_of_mut!((*ui).packer),
            (&raw const crate::event::packer_retired::reovim_packer_host),
        );
    }
}
unsafe extern "C" fn flush_callback(buffer: *mut packer::Buffer) {
    unsafe {
        let h = &crate::api::ui::reovim_api_ui_host;
        let ui = (*buffer).data.cast();
        flush_buffer(h, ui, true);
        alloc(h, ui);
    }
}
unsafe fn flush_callback_kernel(h: &Host, buffer: *mut packer::Buffer) {
    unsafe {
        let ui = (*buffer).data.cast();
        flush_buffer(h, ui, true);
        alloc(h, ui);
    }
}
unsafe fn grid_clear(h: &Host, ui: *mut RemoteUi, grid: i64) {
    unsafe {
        let mut args = [integer(grid)];
        let a = if (*ui).extensions[5] {
            borrowed_array(&mut args)
        } else {
            helpers::empty_array()
        };
        let name = if (*ui).extensions[5] {
            c"grid_clear"
        } else {
            c"clear"
        };
        push(h, ui, name.as_ptr().cast(), a);
    }
}
unsafe fn grid_resize(h: &Host, ui: *mut RemoteUi, grid: i64, width: i64, height: i64) {
    unsafe {
        let mut args = [integer(grid), integer(width), integer(height)];
        let (name, a) = if (*ui).extensions[5] {
            (c"grid_resize", borrowed_array(&mut args))
        } else {
            (*ui).client_col = -1;
            (c"resize", borrowed_array(&mut args[1..]))
        };
        push(h, ui, name.as_ptr().cast(), a);
    }
}
unsafe fn grid_scroll(
    h: &Host,
    ui: *mut RemoteUi,
    grid: i64,
    top: i64,
    bottom: i64,
    left: i64,
    right: i64,
    rows: i64,
    cols: i64,
) {
    unsafe {
        if (*ui).extensions[5] {
            let mut args = [
                integer(grid),
                integer(top),
                integer(bottom),
                integer(left),
                integer(right),
                integer(rows),
                integer(cols),
            ];
            push(
                h,
                ui,
                c"grid_scroll".as_ptr().cast(),
                borrowed_array(&mut args),
            );
        } else {
            let mut args = [
                integer(top),
                integer(bottom - 1),
                integer(left),
                integer(right - 1),
            ];
            push(
                h,
                ui,
                c"set_scroll_region".as_ptr().cast(),
                borrowed_array(&mut args),
            );
            args[0] = integer(rows);
            push(
                h,
                ui,
                c"scroll".as_ptr().cast(),
                borrowed_array(&mut args[..1]),
            );
            args = [
                integer(0),
                integer(((*ui).height - 1) as i64),
                integer(0),
                integer(((*ui).width - 1) as i64),
            ];
            push(
                h,
                ui,
                c"set_scroll_region".as_ptr().cast(),
                borrowed_array(&mut args),
            );
        }
    }
}
unsafe fn colors(
    h: &Host,
    ui: *mut RemoteUi,
    mut fg: i64,
    mut bg: i64,
    mut sp: i64,
    cterm_fg: i64,
    cterm_bg: i64,
) {
    unsafe {
        if !(*ui).extensions[8] {
            let dark =
                **(&raw const crate::startup::globals_retired::p_bg).cast::<*mut u8>() == b'd';
            if fg == -1 {
                fg = if dark { 0xffffff } else { 0 };
            }
            if bg == -1 {
                bg = if dark { 0 } else { 0xffffff };
            }
            if sp == -1 {
                sp = 0xff0000;
            }
        }
        let mut args = [
            integer(fg),
            integer(bg),
            integer(sp),
            integer(cterm_fg),
            integer(cterm_bg),
        ];
        push(
            h,
            ui,
            c"default_colors_set".as_ptr().cast(),
            borrowed_array(&mut args),
        );
        if !(*ui).extensions[5] {
            args[0] = integer(if (*ui).rgb { fg } else { cterm_fg - 1 });
            push(
                h,
                ui,
                c"update_fg".as_ptr().cast(),
                borrowed_array(&mut args[..1]),
            );
            args[0] = integer(if (*ui).rgb { bg } else { cterm_bg - 1 });
            push(
                h,
                ui,
                c"update_bg".as_ptr().cast(),
                borrowed_array(&mut args[..1]),
            );
            args[0] = integer(if (*ui).rgb { sp } else { -1 });
            push(
                h,
                ui,
                c"update_sp".as_ptr().cast(),
                borrowed_array(&mut args[..1]),
            );
        }
    }
}
unsafe fn attr_define(
    h: &Host,
    ui: *mut RemoteUi,
    id: i64,
    rgb: HlAttrs,
    _cterm: HlAttrs,
    info: Array,
) {
    unsafe {
        if !(*ui).extensions[5] {
            return;
        }
        let mut rgb_items: [Pair; 24] = mem::zeroed();
        let mut cterm_items: [Pair; 24] = mem::zeroed();
        let mut rd = Dict {
            size: 0,
            capacity: 24,
            items: rgb_items.as_mut_ptr(),
        };
        let mut cd = Dict {
            size: 0,
            capacity: 24,
            items: cterm_items.as_mut_ptr(),
        };
        highlight::dictionary::hlattrs2dict(
            &mut rd,
            ptr::null_mut(),
            rgb,
            true,
            false,
            &reovim_highlight_core_host,
        );
        highlight::dictionary::hlattrs2dict(
            &mut cd,
            ptr::null_mut(),
            rgb,
            false,
            false,
            &reovim_highlight_core_host,
        );
        if rgb.url >= 0 {
            put(
                &mut rd,
                c"url",
                object_string(borrowed(highlight::hl_get_url(
                    rgb.url as u32,
                    &reovim_highlight_core_host,
                ))),
            );
        }
        let mut args = [
            integer(id),
            object_dict(rd),
            object_dict(cd),
            object_array(if (*ui).extensions[7] {
                info
            } else {
                helpers::empty_array()
            }),
        ];
        push(
            h,
            ui,
            c"hl_attr_define".as_ptr().cast(),
            borrowed_array(&mut args),
        );
    }
}
unsafe fn highlight_set(h: &Host, ui: *mut RemoteUi, id: i32) {
    unsafe {
        if (*ui).highlight == id {
            return;
        }
        (*ui).highlight = id;
        let mut items: [Pair; 24] = mem::zeroed();
        let mut d = Dict {
            size: 0,
            capacity: 24,
            items: items.as_mut_ptr(),
        };
        highlight::dictionary::hlattrs2dict(
            &mut d,
            ptr::null_mut(),
            highlight::syn_attr2entry(id, &reovim_highlight_core_host),
            (*ui).rgb,
            false,
            &reovim_highlight_core_host,
        );
        let mut args = [object_dict(d)];
        push(
            h,
            ui,
            c"highlight_set".as_ptr().cast(),
            borrowed_array(&mut args),
        );
    }
}
unsafe fn cursor(h: &Host, ui: *mut RemoteUi, row: i64, col: i64) {
    unsafe {
        if (*ui).client_row == row && (*ui).client_col == col {
            return;
        }
        (*ui).client_row = row;
        (*ui).client_col = col;
        let mut args = [integer(row), integer(col)];
        push(
            h,
            ui,
            c"cursor_goto".as_ptr().cast(),
            borrowed_array(&mut args),
        );
    }
}
unsafe fn grid_cursor(h: &Host, ui: *mut RemoteUi, grid: i64, row: i64, col: i64) {
    unsafe {
        if (*ui).extensions[5] {
            let mut args = [integer(grid), integer(row), integer(col)];
            push(
                h,
                ui,
                c"grid_cursor_goto".as_ptr().cast(),
                borrowed_array(&mut args),
            );
        } else {
            (*ui).cursor_row = row;
            (*ui).cursor_col = col;
            cursor(h, ui, row, col);
        }
    }
}
unsafe fn put_cell(h: &Host, ui: *mut RemoteUi, cell: *const u8) {
    unsafe {
        (*ui).client_col += 1;
        let mut args = [object_string(borrowed(cell))];
        push(h, ui, c"put".as_ptr().cast(), borrowed_array(&mut args));
    }
}
unsafe fn clear_chunk(h: &Host, ui: *mut RemoteUi, buf: *mut *mut u8, attr: i64, repeat: u32) {
    unsafe {
        (*ui).pending_cells += 1;
        array(buf, 3);
        small(h, buf, c" ".as_ptr().cast(), 1);
        uint(buf, attr as u32);
        uint(buf, repeat);
    }
}
/// Longest ASCII run sent as one `grid_line` element; fits a msgpack fixstr.
const ASCII_RUN_MAX: usize = 31;
const SPACE_SCHAR: u32 = u32::from_ne_bytes([b' ', 0, 0, 0]);

/// The byte of a printable single-byte ASCII schar, the only cells a run may carry.
fn run_byte(cell: u32) -> Option<u8> {
    let [byte, rest @ ..] = cell.to_ne_bytes();
    (rest == [0; 3] && (0x20..0x7f).contains(&byte)).then_some(byte)
}

/// Adjacent distinct printable ASCII cells sharing one attr (`rvi_ascii_runs`).
#[derive(Default)]
struct AsciiRun {
    first: usize,
    attr: i32,
    len: usize,
    bytes: [u8; ASCII_RUN_MAX],
}

enum Element<'a> {
    /// Upstream `[text, attr?, repeat?]` cell.
    Cell {
        first: usize,
        cell: u32,
        attr: i32,
        repeat: u32,
    },
    /// rvi-only `[text, attr, 0]`: every byte of `text` is one cell.
    Run(&'a AsciiRun),
}

/// One `grid_line` event in progress; restarts the event when the buffer fills.
struct LineEncoder {
    grid: u32,
    row: u32,
    start: u32,
    clear_attr: i64,
    lenpos: *mut u8,
    nelem: u32,
    last_hl: i32,
    was_space: bool,
}

unsafe fn grid_line_header(h: &Host, buf: *mut *mut u8, grid: u32, row: u32, col: u32) -> *mut u8 {
    unsafe {
        array(buf, 5);
        uint(buf, grid);
        uint(buf, row);
        uint(buf, col);
        dynamic(h, buf)
    }
}

impl LineEncoder {
    unsafe fn put(&mut self, h: &Host, ui: *mut RemoteUi, buf: *mut *mut u8, element: Element) {
        unsafe {
            // A lone byte goes out as an upstream cell: `[c, attr, 0]` means "no cell".
            let element = match element {
                Element::Run(run) if run.len == 1 => Element::Cell {
                    first: run.first,
                    cell: u32::from_ne_bytes([run.bytes[0], 0, 0, 0]),
                    attr: run.attr,
                    repeat: 1,
                },
                element => element,
            };
            let (first, payload) = match element {
                Element::Cell { first, .. } => (first, MAX_SCHAR_SIZE),
                Element::Run(run) => (run.first, run.len),
            };
            if UI_BUF_SIZE - position(ui) < 2 * (1 + 2 + payload + 5 + 5) + 1
                || (*ui).pending_cells >= 500
            {
                if self.was_space {
                    self.nelem += 1;
                    clear_chunk(h, ui, buf, self.clear_attr, 0);
                }
                word(&mut self.lenpos, self.nelem);
                boolean(buf, false);
                flush_buffer(h, ui, false);
                prepare(h, ui, c"grid_line".as_ptr().cast());
                let col = self.start.wrapping_add(first as u32);
                self.lenpos = grid_line_header(h, buf, self.grid, self.row, col);
                self.nelem = 0;
                self.last_hl = -1;
            }
            self.nelem += 1;
            match element {
                Element::Cell {
                    cell, attr, repeat, ..
                } => {
                    let size = if repeat > 1 {
                        3
                    } else if attr != self.last_hl {
                        2
                    } else {
                        1
                    };
                    array(buf, size);
                    let size_byte = *buf;
                    *buf = (*buf).add(1);
                    let len = grid::schar_get_adv(buf, cell, &reovim_grid_host);
                    *size_byte = 0xa0 | len as u8;
                    if size >= 2 {
                        uint(buf, attr as u32);
                        if size >= 3 {
                            uint(buf, repeat);
                        }
                    }
                    (*ui).pending_cells += repeat.min(2) as usize;
                    self.last_hl = attr;
                    self.was_space = cell == SPACE_SCHAR;
                }
                Element::Run(run) => {
                    array(buf, 3);
                    small(h, buf, run.bytes.as_ptr(), run.len);
                    uint(buf, run.attr as u32);
                    uint(buf, 0);
                    (*ui).pending_cells += run.len;
                    self.last_hl = run.attr;
                    self.was_space = run.bytes[run.len - 1] == b' ';
                }
            }
        }
    }
}

unsafe fn raw_line(
    h: &Host,
    ui: *mut RemoteUi,
    grid: i64,
    row: i64,
    start: i64,
    end: i64,
    clear: i64,
    clear_attr: i64,
    flags: i32,
    chunk: *const u32,
    attrs: *const i32,
) {
    unsafe {
        const { assert!(MAX_SCHAR_SIZE - 1 < 32) };
        if (*ui).extensions[5] {
            prepare(h, ui, c"grid_line".as_ptr().cast());
            let buf = ptr::addr_of_mut!((*ui).packer.cursor);
            let mut line = LineEncoder {
                grid: grid as u32,
                row: row as u32,
                start: start as u32,
                clear_attr,
                lenpos: grid_line_header(h, buf, grid as u32, row as u32, start as u32),
                nelem: 0,
                last_hl: -1,
                was_space: false,
            };
            let ncells = (end - start) as usize;
            let ascii_runs = (*ui).ascii_runs;
            let mut run = AsciiRun::default();
            let mut repeat = 0u32;
            for i in 0..ncells {
                repeat += 1;
                if i == ncells - 1
                    || *attrs.add(i) != *attrs.add(i + 1)
                    || *chunk.add(i) != *chunk.add(i + 1)
                {
                    let cell = *chunk.add(i);
                    let attr = *attrs.add(i);
                    if ascii_runs
                        && repeat == 1
                        && let Some(byte) = run_byte(cell)
                    {
                        if run.len > 0 && (run.attr != attr || run.len == ASCII_RUN_MAX) {
                            line.put(h, ui, buf, Element::Run(&run));
                            run.len = 0;
                        }
                        if run.len == 0 {
                            run.first = i;
                            run.attr = attr;
                        }
                        run.bytes[run.len] = byte;
                        run.len += 1;
                    } else {
                        if run.len > 0 {
                            line.put(h, ui, buf, Element::Run(&run));
                            run.len = 0;
                        }
                        let first = i + 1 - repeat as usize;
                        line.put(
                            h,
                            ui,
                            buf,
                            Element::Cell {
                                first,
                                cell,
                                attr,
                                repeat,
                            },
                        );
                    }
                    repeat = 0;
                }
            }
            if run.len > 0 {
                line.put(h, ui, buf, Element::Run(&run));
            }
            if end < clear || line.was_space {
                line.nelem += 1;
                clear_chunk(h, ui, buf, clear_attr, (clear - end) as u32);
            }
            word(&mut line.lenpos, line.nelem);
            boolean(buf, flags & 1 != 0);
        } else {
            for i in 0..(end - start) as i32 {
                cursor(h, ui, row, start + i as i64);
                highlight_set(h, ui, *attrs.add(i as usize));
                let mut cell = [0u8; 32];
                grid::abi::reovim_grid_schar_get(
                    cell.as_mut_ptr(),
                    *chunk.add(i as usize),
                    (&raw const reovim_grid_host),
                );
                put_cell(h, ui, cell.as_ptr());
                if crate::unicode::reovim_utf_ambiguous(cell.as_ptr(), reovim_unicode_property) {
                    (*ui).client_col = -1;
                }
            }
            if end < clear {
                cursor(h, ui, row, end);
                highlight_set(h, ui, clear_attr as i32);
                if clear_attr == 0
                    && clear
                        == *(&raw const crate::startup::globals_retired::Columns).cast::<i32>()
                            as i64
                {
                    push(h, ui, c"eol_clear".as_ptr().cast(), helpers::empty_array());
                } else {
                    for _ in end..clear {
                        put_cell(h, ui, c" ".as_ptr().cast());
                    }
                }
            }
        }
    }
}
unsafe fn flush(h: &Host, ui: *mut RemoteUi) {
    unsafe {
        if (*ui).events > 0 || (*ui).flushed_events {
            if !(*ui).extensions[5] {
                cursor(h, ui, (*ui).cursor_row, (*ui).cursor_col);
            }
            push(h, ui, c"flush".as_ptr().cast(), helpers::empty_array());
            flush_buffer(h, ui, false);
            (*ui).flushed_events = false;
        }
    }
}
unsafe fn ui_send(h: &Host, ui: *mut RemoteUi, content: String) {
    unsafe {
        if !(*ui).stdout_tty {
            return;
        }
        let mut args = [object_string(content)];
        push(h, ui, c"ui_send".as_ptr().cast(), borrowed_array(&mut args));
    }
}
unsafe fn pending(h: &Host, ui: *mut RemoteUi) {
    unsafe { flush_buffer(h, ui, false) }
}
unsafe fn contents(h: &Host, ui: *mut RemoteUi, input: Array, a: *mut Arena) -> Array {
    unsafe {
        let mut out =
            helpers::arena_array(&crate::api::helpers::reovim_api_helpers_host, a, input.size);
        for i in 0..input.size {
            let item = (*input.items.add(i)).data.array;
            let attr = (*item.items).data.integer as i32;
            let mut d = helpers::empty_dict();
            if attr != 0 {
                d = helpers::arena_dict(&crate::api::helpers::reovim_api_helpers_host, a, 24);
                highlight::dictionary::hlattrs2dict(
                    &mut d,
                    ptr::null_mut(),
                    highlight::syn_attr2entry(attr, &reovim_highlight_core_host),
                    (*ui).rgb,
                    false,
                    &reovim_highlight_core_host,
                );
            }
            let pair = [object_dict(d), *item.items.add(1)];
            let mut entry =
                helpers::arena_array(&crate::api::helpers::reovim_api_helpers_host, a, 2);
            ptr::copy_nonoverlapping(pair.as_ptr(), entry.items, 2);
            entry.size = 2;
            out.items.add(out.size).write(object_array(entry));
            out.size += 1;
        }
        out
    }
}
unsafe fn firstarg(h: &Host, ui: *mut RemoteUi, args: Array, a: *mut Arena) -> Array {
    unsafe {
        let mut out =
            helpers::arena_array(&crate::api::helpers::reovim_api_helpers_host, a, args.size);
        out.items
            .write(object_array(contents(h, ui, (*args.items).data.array, a)));
        for i in 1..args.size {
            out.items.add(i).write(*args.items.add(i));
        }
        out.size = args.size;
        out
    }
}
unsafe fn event(h: &Host, ui: *mut RemoteUi, name: *mut u8, args: Array) {
    unsafe {
        let mut arena: Arena = mem::zeroed();
        let a = &mut arena;
        let mut translated = false;
        let mut actual_name = name.cast_const();
        'translate: {
            let key = CStr::from_ptr(name.cast()).to_bytes();
            if !(*ui).extensions[5] {
                if key == b"cmdline_show" || key == b"cmdline_block_append" {
                    let new = firstarg(h, ui, args, a);
                    push(h, ui, name, new);
                    translated = true;
                    break 'translate;
                }
                if key == b"cmdline_block_show" {
                    let block = (*args.items).data.array;
                    let mut new = helpers::arena_array(
                        &crate::api::helpers::reovim_api_helpers_host,
                        a,
                        block.size,
                    );
                    for i in 0..block.size {
                        new.items.add(i).write(object_array(contents(
                            h,
                            ui,
                            (*block.items.add(i)).data.array,
                            a,
                        )));
                    }
                    new.size = block.size;
                    let mut out = [object_array(new)];
                    push(h, ui, name, borrowed_array(&mut out));
                    translated = true;
                    break 'translate;
                }
            }
            if (*ui).extensions[3] {
                if key == b"popupmenu_show" {
                    (*ui).wildmenu_active =
                        (*args.items.add(4)).data.integer == -1 || !(*ui).extensions[1];
                    if (*ui).wildmenu_active {
                        let items = (*args.items).data.array;
                        let mut new = helpers::arena_array(
                            &crate::api::helpers::reovim_api_helpers_host,
                            a,
                            items.size,
                        );
                        for i in 0..items.size {
                            new.items
                                .add(i)
                                .write(*(*items.items.add(i)).data.array.items);
                        }
                        new.size = items.size;
                        let mut out = [object_array(new)];
                        push(
                            h,
                            ui,
                            c"wildmenu_show".as_ptr().cast(),
                            borrowed_array(&mut out),
                        );
                        if (*args.items.add(1)).data.integer != -1 {
                            out[0] = *args.items.add(1);
                            push(
                                h,
                                ui,
                                c"wildmenu_select".as_ptr().cast(),
                                borrowed_array(&mut out),
                            );
                        }
                        translated = true;
                        break 'translate;
                    }
                } else if key == b"popupmenu_select" && (*ui).wildmenu_active {
                    actual_name = c"wildmenu_select".as_ptr().cast();
                } else if key == b"popupmenu_hide" && (*ui).wildmenu_active {
                    actual_name = c"wildmenu_hide".as_ptr().cast();
                }
            }
            push(h, ui, actual_name, args);
        }
        if translated {
            let memory =
                allocation::reovim_arena_finish(a, crate::api::helpers::helpers_hf::allocation());
            allocation::reovim_arena_mem_free(
                memory,
                crate::api::helpers::helpers_hf::allocation(),
            );
        }
    }
}
macro_rules! export {($symbol:ident,$f:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Actual Native UI/argument storage and immutable Host remain valid through the call.
 pub unsafe extern "C-unwind" fn $symbol(h:*const Host,$($arg:$ty),*)->$ret{unsafe{$f(&*h,$($arg),*)}}
};}
macro_rules! export_c {($symbol:ident,$f:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Actual Native UI/argument storage and immutable Host remain valid through the call.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $symbol(h:*const Host,$($arg:$ty),*)->$ret{unsafe{$f(&*h,$($arg),*)}}
};}
export!(reovim_api_ui_dyn16,dynamic,(buf:*mut *mut u8)->*mut u8);
export!(reovim_api_ui_small,small,(buf:*mut *mut u8,p:*const u8,n:usize)->());
export!(reovim_api_ui_destroy,destroy,(ui:*mut RemoteUi)->());
export!(reovim_api_ui_finish_event,finish_event,(ui:*mut RemoteUi)->());
export_c!(reovim_api_ui_alloc,alloc,(ui:*mut RemoteUi)->());
export!(reovim_api_ui_prepare,prepare,(ui:*mut RemoteUi,name:*const u8)->());
export_c!(reovim_api_ui_push,push,(ui:*mut RemoteUi,name:*const u8,args:Array)->());
export_c!(reovim_api_ui_flush_callback,flush_callback_kernel,(buffer:*mut packer::Buffer)->());
export!(reovim_api_ui_grid_clear,grid_clear,(ui:*mut RemoteUi,grid:i64)->());
export!(reovim_api_ui_grid_resize,grid_resize,(ui:*mut RemoteUi,grid:i64,width:i64,height:i64)->());
export!(reovim_api_ui_grid_scroll,grid_scroll,(ui:*mut RemoteUi,grid:i64,top:i64,bottom:i64,left:i64,right:i64,rows:i64,cols:i64)->());
export!(reovim_api_ui_colors,colors,(ui:*mut RemoteUi,fg:i64,bg:i64,sp:i64,cterm_fg:i64,cterm_bg:i64)->());
export!(reovim_api_ui_attr_define,attr_define,(ui:*mut RemoteUi,id:i64,rgb:HlAttrs,cterm:HlAttrs,info:Array)->());
export!(reovim_api_ui_highlight,highlight_set,(ui:*mut RemoteUi,id:i32)->());
export!(reovim_api_ui_grid_cursor,grid_cursor,(ui:*mut RemoteUi,grid:i64,row:i64,col:i64)->());
export!(reovim_api_ui_cursor,cursor,(ui:*mut RemoteUi,row:i64,col:i64)->());
export!(reovim_api_ui_put,put_cell,(ui:*mut RemoteUi,cell:*const u8)->());
export_c!(reovim_api_ui_line,raw_line,(ui:*mut RemoteUi,grid:i64,row:i64,start:i64,end:i64,clear:i64,clear_attr:i64,flags:i32,chunk:*const u32,attrs:*const i32)->());
export_c!(reovim_api_ui_flush_buffer,flush_buffer,(ui:*mut RemoteUi,incomplete:bool)->());
export_c!(reovim_api_ui_flush,flush,(ui:*mut RemoteUi)->());
export!(reovim_api_ui_send,ui_send,(ui:*mut RemoteUi,content:String)->());
export!(reovim_api_ui_pending,pending,(ui:*mut RemoteUi)->());
export!(reovim_api_ui_contents,contents,(ui:*mut RemoteUi,input:Array,a:*mut Arena)->Array);
export!(reovim_api_ui_firstarg,firstarg,(ui:*mut RemoteUi,args:Array,a:*mut Arena)->Array);
export!(reovim_api_ui_event,event,(ui:*mut RemoteUi,name:*mut u8,args:Array)->());
unsafe fn lookup(h: &Host, id: u64, e: *mut crate::decoration::ApiError) -> *mut RemoteUi {
    unsafe {
        let slot = crate::maps::reovim_map_ref(
            &raw mut CONNECTED_UIS,
            ptr::addr_of!(id).cast(),
            8,
            1,
            mem::size_of::<*mut RemoteUi>(),
            ptr::null_mut(),
            (&raw const reovim_array_host),
        );
        let ui = if slot.is_null() {
            ptr::null_mut()
        } else {
            slot.cast::<*mut RemoteUi>().read()
        };
        if ui.is_null() && !e.is_null() {
            let text = format!("UI not attached to channel: {}", id as i64);
            helpers::set_error(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                0,
                text.as_bytes(),
            );
        }
        ui
    }
}
unsafe fn disconnect(h: &Host, mut id: u64, e: *mut crate::decoration::ApiError, error_exit: bool) {
    unsafe {
        let ui = lookup(h, id, e);
        if ui.is_null() {
            return;
        }
        if error_exit {
            let mut args = [integer(0)];
            push(
                h,
                ui,
                c"error_exit".as_ptr().cast(),
                borrowed_array(&mut args),
            );
            flush_buffer(h, ui, false);
        }
        let mut removed = ptr::null_mut::<RemoteUi>();
        crate::maps::reovim_map_del(
            &raw mut CONNECTED_UIS,
            ptr::addr_of_mut!(id).cast(),
            8,
            1,
            mem::size_of::<*mut RemoteUi>(),
            ptr::addr_of_mut!(removed).cast(),
            ptr::null_mut(),
            (&raw const reovim_array_host),
        );
        crate::ui::reovim_ui_detach_impl(
            ui.cast(),
            id,
            (&raw const crate::ui::retired::reovim_ui_host),
        );
        let channel =
            crate::event::channel::find(id, &crate::event::channel::retired::reovim_channel_host);
        if !channel.is_null() {
            let rpc = channel
                .byte_add(crate::event::channel::RPC_OFFSET)
                .cast::<rpc_channel::State>();
            if (*rpc).ui == ui.cast() {
                (*rpc).ui = ptr::null_mut();
            }
        }
        destroy(h, ui);
    }
}
unsafe fn free_all(h: &Host) {
    unsafe {
        let mut i = 0;
        let connected = &raw mut CONNECTED_UIS;
        while i < (*connected).set.hash.keys {
            let ui = (*connected)
                .values
                .cast::<*mut RemoteUi>()
                .add(i as usize)
                .read();
            destroy(h, ui);
            i += 1;
        }
        crate::maps::reovim_map_destroy(&raw mut CONNECTED_UIS, (&raw const reovim_array_host));
    }
}
unsafe fn wait(h: &Host) {
    unsafe {
        let r = crate::event::runtime::native_host();
        while crate::ui::reovim_ui_active(&raw const crate::ui::retired::reovim_ui_host) == 0 {
            let q: *mut crate::event::multiqueue::Queue = crate::event::loop_state::read(
                (&raw mut crate::startup::globals_retired::main_loop).cast::<c_void>(),
                crate::event::runtime::LOOP_EVENTS,
            );
            if !q.is_null()
                && !crate::event::multiqueue::reovim_multiqueue_empty(
                    q,
                    crate::event::runtime::runtime_hf::allocation(),
                )
            {
                crate::event::multiqueue::reovim_multiqueue_process_events(
                    q,
                    crate::event::runtime::runtime_hf::allocation(),
                );
            } else {
                crate::event::loop_state::reovim_event_loop_loop_poll_events(
                    (&raw mut crate::startup::globals_retired::main_loop).cast::<c_void>(),
                    -1,
                    r,
                );
            }
        }
    }
}
unsafe fn set_option(
    h: &Host,
    ui: *mut RemoteUi,
    init: bool,
    name: String,
    value: Object,
    e: *mut crate::decoration::ApiError,
) {
    unsafe {
        let key = CStr::from_ptr(name.data.cast()).to_bytes();
        let want = match key {
            b"override" | b"rgb" | b"stdin_tty" | b"stdout_tty" | b"rvi_ascii_runs" => Some(1),
            b"term_name" => Some(4),
            b"term_colors" | b"stdin_fd" => Some(2),
            _ => None,
        };
        if let Some(kind) = want
            && value.kind != kind
        {
            helpers::expected(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                name.data,
                helpers::reovim_api_api_typename(kind),
                helpers::reovim_api_api_typename(value.kind),
            );
            return;
        }
        match key {
            b"override" => {
                (*ui).override_capabilities = value.data.boolean;
                return;
            }
            b"rvi_ascii_runs" => {
                (*ui).ascii_runs = value.data.boolean;
                return;
            }
            b"rgb" => {
                (*ui).rgb = value.data.boolean;
                if !init && !(*ui).extensions[5] {
                    crate::ui::reovim_ui_refresh(&raw const crate::ui::retired::reovim_ui_host);
                }
                return;
            }
            b"term_name" => {
                let string = helpers::reovim_api_string_to_cstr(
                    (&raw const crate::api::helpers::reovim_api_helpers_host),
                    value.data.string,
                );
                crate::options::reovim_set_tty_option(
                    c"term".as_ptr().cast(),
                    string,
                    (*crate::ui::retired::reovim_ui_host.messages()).options(),
                );
                (*ui).term_name = helpers::reovim_api_string_to_cstr(
                    (&raw const crate::api::helpers::reovim_api_helpers_host),
                    value.data.string,
                );
                return;
            }
            b"term_colors" => {
                *(&raw mut crate::startup::globals_retired::t_colors).cast::<i32>() =
                    value.data.integer as i32;
                (*ui).term_colors = value.data.integer as i32;
                return;
            }
            b"stdin_fd" => {
                if value.data.integer < 0 {
                    helpers::invalid(
                        &crate::api::helpers::reovim_api_helpers_host,
                        e,
                        c"stdin_fd".as_ptr().cast(),
                        ptr::null(),
                        value.data.integer,
                        true,
                    );
                    return;
                }
                if *(&raw const crate::startup::globals_retired::starting).cast::<i32>()
                    != NO_SCREEN
                {
                    helpers::set_error(
                        &crate::api::helpers::reovim_api_helpers_host,
                        e,
                        1,
                        b"stdin_fd can only be used with first attached UI",
                    );
                    return;
                }
                *(&raw mut crate::startup::globals_retired::stdin_fd).cast::<i32>() =
                    value.data.integer as i32;
                return;
            }
            b"stdin_tty" => {
                if (*ui).channel == CHAN_STDIO {
                    *(&raw mut crate::startup::globals_retired::stdin_isatty).cast::<bool>() =
                        value.data.boolean;
                }
                (*ui).stdin_tty = value.data.boolean;
                return;
            }
            b"stdout_tty" => {
                if (*ui).channel == CHAN_STDIO {
                    *(&raw mut crate::startup::globals_retired::stdout_isatty).cast::<bool>() =
                        value.data.boolean;
                }
                (*ui).stdout_tty = value.data.boolean;
                return;
            }
            _ => {}
        }
        let legacy = key == b"popupmenu_external";
        for i in 0..10 {
            if CStr::from_ptr(
                (*(&raw const crate::startup::globals_retired::ui_ext_names)
                    .cast::<*const u8>()
                    .add(i))
                .cast(),
            )
            .to_bytes()
                == key
                || (i == 1 && legacy)
            {
                if value.kind != 1 {
                    helpers::expected(
                        &crate::api::helpers::reovim_api_helpers_host,
                        e,
                        name.data,
                        c"Boolean".as_ptr().cast(),
                        helpers::reovim_api_api_typename(value.kind),
                    );
                    return;
                }
                let enabled = value.data.boolean;
                if !init && i == 5 && enabled != (*ui).extensions[i] {
                    helpers::set_error(
                        &crate::api::helpers::reovim_api_helpers_host,
                        e,
                        1,
                        b"ext_linegrid option cannot be changed",
                    );
                }
                (*ui).extensions[i] = enabled;
                if !init {
                    crate::ui::reovim_ui_set_ext_option(
                        ui.cast(),
                        i as i32,
                        enabled,
                        (&raw const crate::ui::retired::reovim_ui_host),
                    );
                }
                return;
            }
        }
        helpers::invalid(
            &crate::api::helpers::reovim_api_helpers_host,
            e,
            c"UI option".as_ptr().cast(),
            name.data,
            0,
            true,
        );
    }
}
unsafe fn attach(
    h: &Host,
    id: u64,
    width: i64,
    height: i64,
    options: Dict,
    e: *mut crate::decoration::ApiError,
) {
    unsafe {
        if !lookup(h, id, ptr::null_mut()).is_null() {
            let text = format!("UI already attached to channel: {}", id as i64);
            helpers::set_error(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                0,
                text.as_bytes(),
            );
            return;
        }
        if !crate::ui::reovim_ui_can_attach_more(&raw const crate::ui::retired::reovim_ui_host) {
            helpers::set_error(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                0,
                b"Maximum UI count reached",
            );
            return;
        }
        if width <= 0 || height <= 0 {
            helpers::set_error(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                1,
                b"Expected width > 0 and height > 0",
            );
            return;
        }
        let ui = allocation::reovim_xcalloc(
            1,
            mem::size_of::<RemoteUi>(),
            crate::api::helpers::helpers_hf::allocation(),
        )
        .cast::<RemoteUi>();
        (*ui).channel = id;
        (*ui).width = width as i32;
        (*ui).height = height as i32;
        (*ui).popup_row = -1.0;
        (*ui).popup_col = -1.0;
        (*ui).rgb = true;
        for i in 0..options.size {
            let item = *options.items.add(i);
            set_option(h, ui, true, item.key, item.value, e);
            if (*e).kind != -1 {
                allocation::reovim_xfree(ui.cast(), crate::api::helpers::helpers_hf::allocation());
                return;
            }
        }
        if (*ui).extensions[7] || (*ui).extensions[6] {
            (*ui).extensions[5] = true;
        }
        if (*ui).extensions[4] {
            (*ui).extensions[5] = true;
            (*ui).extensions[0] = true;
        }
        (*ui).client_col = -1;
        (*ui).packer = packer::Buffer {
            start: ptr::null_mut(),
            cursor: ptr::null_mut(),
            end: ptr::null_mut(),
            data: ui.cast(),
            integer: 0,
            flush: flush_callback,
        };
        let initial = ptr::null_mut::<RemoteUi>();
        let slot = crate::maps::reovim_map_put_ref(
            &raw mut CONNECTED_UIS,
            ptr::addr_of!(id).cast(),
            8,
            1,
            mem::size_of::<*mut RemoteUi>(),
            ptr::addr_of!(initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            (&raw const reovim_array_host),
        );
        slot.cast::<*mut RemoteUi>().write(ui);
        *(&raw mut crate::startup::globals_retired::current_ui).cast::<u64>() = id;
        crate::ui::reovim_ui_attach_impl(
            ui.cast(),
            id,
            (&raw const crate::ui::retired::reovim_ui_host),
        );
        let ch =
            crate::event::channel::find(id, &crate::event::channel::retired::reovim_channel_host);
        if !ch.is_null() {
            (*ch.byte_add(crate::event::channel::RPC_OFFSET)
                .cast::<rpc_channel::State>())
            .ui = ui.cast();
        }
        may_trigger_vim_suspend_resume(false);
    }
}
unsafe fn legacy_attach(
    h: &Host,
    id: u64,
    width: i64,
    height: i64,
    rgb: bool,
    e: *mut crate::decoration::ApiError,
) {
    unsafe {
        let mut pair = Pair {
            key: borrowed(c"rgb".as_ptr().cast()),
            value: Object {
                kind: 1,
                data: ApiData { boolean: rgb },
            },
        };
        attach(
            h,
            id,
            width,
            height,
            Dict {
                size: 1,
                capacity: 1,
                items: &mut pair,
            },
            e,
        );
    }
}
unsafe fn focus(h: &Host, id: u64, gained: bool, e: *mut crate::decoration::ApiError) {
    unsafe {
        if lookup(h, id, e).is_null() {
            return;
        }
        if gained {
            *(&raw mut crate::startup::globals_retired::current_ui).cast::<u64>() = id;
            may_trigger_vim_suspend_resume(false);
        }
        do_autocmd_focusgained(gained);
    }
}
unsafe fn detach(h: &Host, id: u64, e: *mut crate::decoration::ApiError) {
    unsafe { disconnect(h, id, e, false) }
}
unsafe fn connect(h: &Host, id: u64, address: *mut u8, e: *mut crate::decoration::ApiError) {
    unsafe {
        let ui = lookup(h, id, e);
        if ui.is_null() {
            return;
        }
        let mut args = [object_string(borrowed(address))];
        push(h, ui, c"connect".as_ptr().cast(), borrowed_array(&mut args));
    }
}
unsafe fn stop(_h: &Host, _ui: *mut RemoteUi) {}
unsafe fn resize(h: &Host, id: u64, width: i64, height: i64, e: *mut crate::decoration::ApiError) {
    unsafe {
        let ui = lookup(h, id, e);
        if ui.is_null() {
            return;
        }
        if width <= 0 || height <= 0 {
            helpers::set_error(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                1,
                b"Expected width > 0 and height > 0",
            );
            return;
        }
        (*ui).width = width as i32;
        (*ui).height = height as i32;
        crate::ui::reovim_ui_refresh(&raw const crate::ui::retired::reovim_ui_host);
    }
}
unsafe fn option(
    h: &Host,
    id: u64,
    name: String,
    value: Object,
    e: *mut crate::decoration::ApiError,
) {
    unsafe {
        let ui = lookup(h, id, e);
        if !ui.is_null() {
            set_option(h, ui, false, name, value, e);
        }
    }
}
unsafe fn resize_grid(
    h: &Host,
    id: u64,
    grid: i64,
    width: i64,
    height: i64,
    e: *mut crate::decoration::ApiError,
) {
    unsafe {
        if lookup(h, id, e).is_null() {
            return;
        }
        if grid == 1 {
            resize(h, id, width, height, e);
        } else {
            crate::ui::reovim_ui_grid_resize(
                grid as i32,
                width as i32,
                height as i32,
                e,
                (&raw const crate::ui::retired::reovim_ui_host),
            );
        }
    }
}
unsafe fn popup_height(h: &Host, id: u64, height: i64, e: *mut crate::decoration::ApiError) {
    unsafe {
        let ui = lookup(h, id, e);
        if ui.is_null() {
            return;
        }
        if height <= 0 {
            helpers::set_error(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                1,
                b"Expected pum height > 0",
            );
            return;
        }
        if !(*ui).extensions[1] {
            helpers::set_error(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                1,
                b"UI must support the ext_popupmenu option",
            );
            return;
        }
        (*ui).popup_lines = height as i32;
    }
}
unsafe fn popup_bounds(
    h: &Host,
    id: u64,
    width: f64,
    height: f64,
    row: f64,
    col: f64,
    e: *mut crate::decoration::ApiError,
) {
    unsafe {
        let ui = lookup(h, id, e);
        if ui.is_null() {
            return;
        }
        if !(*ui).extensions[1] {
            helpers::set_error(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                1,
                b"UI must support the ext_popupmenu option",
            );
            return;
        }
        if width <= 0.0 {
            helpers::set_error(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                1,
                b"Expected width > 0",
            );
            return;
        } else if height <= 0.0 {
            helpers::set_error(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                1,
                b"Expected height > 0",
            );
            return;
        }
        (*ui).popup_row = row;
        (*ui).popup_col = col;
        (*ui).popup_width = width;
        (*ui).popup_height = height;
        (*ui).popup_position = true;
    }
}
unsafe fn broadcast(h: &Host, _id: u64, content: String, _e: *mut crate::decoration::ApiError) {
    unsafe {
        let mut i = 0;
        let mut any = false;
        while i < *crate::ui::retired::reovim_ui_host.count() {
            let ui = *crate::ui::retired::reovim_ui_host.clients().add(i);
            ui_send(h, ui.cast(), content);
            any = true;
            i += 1;
        }
        if any {
            crate::ui::reovim_ui_log(
                c"ui_send".as_ptr().cast(),
                (&raw const crate::ui::retired::reovim_ui_host),
            );
        }
    }
}
export!(reovim_api_ui_lookup,lookup,(id:u64,e:*mut crate::decoration::ApiError)->*mut RemoteUi);
export!(reovim_api_ui_disconnect,disconnect,(id:u64,e:*mut crate::decoration::ApiError,error_exit:bool)->());
export!(reovim_api_ui_free_all,free_all,()->());
export!(reovim_api_ui_wait,wait,()->());
export!(reovim_api_ui_attach,attach,(id:u64,width:i64,height:i64,options:Dict,e:*mut crate::decoration::ApiError)->());
export!(reovim_api_ui_legacy_attach,legacy_attach,(id:u64,width:i64,height:i64,rgb:bool,e:*mut crate::decoration::ApiError)->());
export!(reovim_api_ui_focus,focus,(id:u64,gained:bool,e:*mut crate::decoration::ApiError)->());
export!(reovim_api_ui_detach,detach,(id:u64,e:*mut crate::decoration::ApiError)->());
export!(reovim_api_ui_connect,connect,(id:u64,address:*mut u8,e:*mut crate::decoration::ApiError)->());
export!(reovim_api_ui_stop,stop,(ui:*mut RemoteUi)->());
export!(reovim_api_ui_resize,resize,(id:u64,width:i64,height:i64,e:*mut crate::decoration::ApiError)->());
export!(reovim_api_ui_option,option,(id:u64,name:String,value:Object,e:*mut crate::decoration::ApiError)->());
export!(reovim_api_ui_set_option,set_option,(ui:*mut RemoteUi,init:bool,name:String,value:Object,e:*mut crate::decoration::ApiError)->());
export!(reovim_api_ui_resize_grid,resize_grid,(id:u64,grid:i64,width:i64,height:i64,e:*mut crate::decoration::ApiError)->());
export!(reovim_api_ui_popup_height,popup_height,(id:u64,height:i64,e:*mut crate::decoration::ApiError)->());
export!(reovim_api_ui_popup_bounds,popup_bounds,(id:u64,width:f64,height:f64,row:f64,col:f64,e:*mut crate::decoration::ApiError)->());
export!(reovim_api_ui_broadcast,broadcast,(id:u64,content:String,e:*mut crate::decoration::ApiError)->());

// Retired `api/ui.c` entry points: exact C names and ABI, calling the Rust kernels directly
// with the Rust-owned Host table.
type ApiError = crate::decoration::ApiError;
macro_rules! entry {($symbol:ident,$f:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the retired C entry point's argument, ownership and lifetime contract.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $symbol($($arg:$ty),*)->$ret{unsafe{$f(&crate::api::ui::reovim_api_ui_host,$($arg),*)}}
};}
entry!(remote_ui_disconnect,disconnect,(id:u64,e:*mut ApiError,error_exit:bool)->());
// C defines this only under EXITFREE;the unconditional export is unreferenced otherwise.
entry!(remote_ui_free_all_mem,free_all,()->());
entry!(remote_ui_wait_for_attach,wait,()->());
entry!(nvim_ui_attach,attach,(id:u64,width:i64,height:i64,options:Dict,e:*mut ApiError)->());
entry!(ui_attach,legacy_attach,(id:u64,width:i64,height:i64,rgb:bool,e:*mut ApiError)->());
entry!(nvim_ui_set_focus,focus,(id:u64,gained:bool,e:*mut ApiError)->());
entry!(nvim_ui_detach,detach,(id:u64,e:*mut ApiError)->());
entry!(remote_ui_connect,connect,(id:u64,address:*mut u8,e:*mut ApiError)->());
entry!(remote_ui_stop,stop,(ui:*mut RemoteUi)->());
entry!(nvim_ui_try_resize,resize,(id:u64,width:i64,height:i64,e:*mut ApiError)->());
entry!(nvim_ui_set_option,option,(id:u64,name:String,value:Object,e:*mut ApiError)->());
entry!(nvim_ui_try_resize_grid,resize_grid,(id:u64,grid:i64,width:i64,height:i64,e:*mut ApiError)->());
entry!(nvim_ui_pum_set_height,popup_height,(id:u64,height:i64,e:*mut ApiError)->());
entry!(nvim_ui_pum_set_bounds,popup_bounds,(id:u64,width:f64,height:f64,row:f64,col:f64,e:*mut ApiError)->());
entry!(remote_ui_grid_clear,grid_clear,(ui:*mut RemoteUi,grid:i64)->());
entry!(remote_ui_grid_resize,grid_resize,(ui:*mut RemoteUi,grid:i64,width:i64,height:i64)->());
entry!(remote_ui_grid_scroll,grid_scroll,(ui:*mut RemoteUi,grid:i64,top:i64,bottom:i64,left:i64,right:i64,rows:i64,cols:i64)->());
entry!(remote_ui_default_colors_set,colors,(ui:*mut RemoteUi,fg:i64,bg:i64,sp:i64,cterm_fg:i64,cterm_bg:i64)->());
entry!(remote_ui_hl_attr_define,attr_define,(ui:*mut RemoteUi,id:i64,rgb:HlAttrs,cterm:HlAttrs,info:Array)->());
entry!(remote_ui_highlight_set,highlight_set,(ui:*mut RemoteUi,id:i32)->());
entry!(remote_ui_grid_cursor_goto,grid_cursor,(ui:*mut RemoteUi,grid:i64,row:i64,col:i64)->());
entry!(remote_ui_cursor_goto,cursor,(ui:*mut RemoteUi,row:i64,col:i64)->());
entry!(remote_ui_put,put_cell,(ui:*mut RemoteUi,cell:*const u8)->());
entry!(remote_ui_raw_line,raw_line,(ui:*mut RemoteUi,grid:i64,row:i64,start:i64,end:i64,clear:i64,clear_attr:i64,flags:i32,chunk:*const u32,attrs:*const i32)->());
entry!(remote_ui_flush,flush,(ui:*mut RemoteUi)->());
entry!(remote_ui_ui_send,ui_send,(ui:*mut RemoteUi,content:String)->());
entry!(remote_ui_flush_pending_data,pending,(ui:*mut RemoteUi)->());
entry!(remote_ui_event,event,(ui:*mut RemoteUi,name:*mut u8,args:Array)->());
entry!(nvim_ui_send,broadcast,(id:u64,content:String,e:*mut ApiError)->());

// Retired `ui_events_remote.generated.h` (gen_api_ui_events.lua over api/ui_events.in.h):
// one `push_call` per non-`remote_impl`/non-`client_impl` event, args in declaration order.
fn boolean_object(b: bool) -> Object {
    Object {
        kind: 1,
        data: ApiData { boolean: b },
    }
}
fn window_object(w: i32) -> Object {
    Object {
        kind: 9,
        data: ApiData {
            integer: i64::from(w),
        },
    }
}
unsafe fn push_event(ui: *mut RemoteUi, name: &'static CStr, args: &mut [Object]) {
    unsafe {
        // `noargs` is the immutable `ARRAY_DICT_INIT` global.
        let args = if args.is_empty() {
            helpers::empty_array()
        } else {
            borrowed_array(args)
        };
        push(
            &crate::api::ui::reovim_api_ui_host,
            ui,
            name.as_ptr().cast(),
            args,
        )
    }
}
macro_rules! event {($symbol:ident,$name:literal,($($arg:ident:$ty:ty=>$obj:expr),*))=>{
 /// # Safety
 /// Retains the generated C remote UI event contract;`ui` is an attached Native RemoteUI.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $symbol(ui:*mut RemoteUi$(,$arg:$ty)*){unsafe{push_event(ui,$name,&mut [$($obj),*])}}
};}
event!(remote_ui_mode_info_set,c"mode_info_set",(enabled:bool=>boolean_object(enabled),cursor_styles:Array=>object_array(cursor_styles)));
event!(remote_ui_update_menu, c"update_menu", ());
event!(remote_ui_busy_start, c"busy_start", ());
event!(remote_ui_busy_stop, c"busy_stop", ());
event!(remote_ui_mouse_on, c"mouse_on", ());
event!(remote_ui_mouse_off, c"mouse_off", ());
event!(remote_ui_mode_change,c"mode_change",(mode:String=>object_string(mode),mode_idx:i64=>integer(mode_idx)));
event!(remote_ui_bell, c"bell", ());
event!(remote_ui_visual_bell, c"visual_bell", ());
event!(remote_ui_suspend, c"suspend", ());
event!(remote_ui_set_title,c"set_title",(title:String=>object_string(title)));
event!(remote_ui_set_icon,c"set_icon",(icon:String=>object_string(icon)));
event!(remote_ui_screenshot,c"screenshot",(path:String=>object_string(path)));
event!(remote_ui_option_set,c"option_set",(name:String=>object_string(name),value:Object=>value));
event!(remote_ui_chdir,c"chdir",(path:String=>object_string(path)));
event!(remote_ui_hl_group_set,c"hl_group_set",(name:String=>object_string(name),id:i64=>integer(id)));
event!(remote_ui_msg_set_pos,c"msg_set_pos",(grid:i64=>integer(grid),row:i64=>integer(row),scrolled:bool=>boolean_object(scrolled),sep_char:String=>object_string(sep_char),zindex:i64=>integer(zindex),compindex:i64=>integer(compindex)));
event!(remote_ui_win_viewport,c"win_viewport",(grid:i64=>integer(grid),win:i32=>window_object(win),topline:i64=>integer(topline),botline:i64=>integer(botline),curline:i64=>integer(curline),curcol:i64=>integer(curcol),line_count:i64=>integer(line_count),scroll_delta:i64=>integer(scroll_delta)));
event!(remote_ui_win_viewport_margins,c"win_viewport_margins",(grid:i64=>integer(grid),win:i32=>window_object(win),top:i64=>integer(top),bottom:i64=>integer(bottom),left:i64=>integer(left),right:i64=>integer(right)));
event!(remote_ui_error_exit,c"error_exit",(status:i64=>integer(status)));
