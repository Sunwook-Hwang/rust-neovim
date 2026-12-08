#![allow(unused_variables)]
//! Remote redraw serialization owns event grouping and buffer lifetime in Rust.
#![allow(clippy::too_many_arguments)]
use super::helpers;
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
    mem, ptr, slice,
};
use std::{cell::RefCell, collections::HashMap};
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
/// Safe Rust registry of attached remote UIs (`connected_uis`), replacing the C `Map`
/// (`SyncCell<crate::maps::Map>`) and `reovim_map_{ref,put_ref,del,destroy}` calls.
struct ConnectedUiRegistry<T> {
    by_channel: HashMap<u64, T>,
}

impl<T: Copy> ConnectedUiRegistry<T> {
    fn new() -> Self {
        Self {
            by_channel: HashMap::new(),
        }
    }

    fn get(&self, id: u64) -> Option<T> {
        self.by_channel.get(&id).copied()
    }

    fn insert(&mut self, id: u64, ui: T) {
        self.by_channel.insert(id, ui);
    }

    fn remove(&mut self, id: u64) -> Option<T> {
        self.by_channel.remove(&id)
    }

    fn drain_all(&mut self) -> Vec<T> {
        self.by_channel.drain().map(|(_, ui)| ui).collect()
    }
}

std::thread_local! {
    static CONNECTED_UIS: RefCell<ConnectedUiRegistry<*mut RemoteUi>> =
        RefCell::new(ConnectedUiRegistry::new());
}

use crate::autocmd::retired::do_autocmd_focusgained;
pub(crate) use crate::autocmd::retired::may_trigger_vim_suspend_resume;
use crate::value::mbyte::retired::reovim_unicode_property;
// `UI_BUF_SIZE` (`ARENA_BLOCK_SIZE`), `EVENT_BUF_SIZE`, `MAX_SCHAR_SIZE`, `NO_SCREEN`, `CHAN_STDIO`.
const UI_BUF_SIZE: usize = 4096;
const EVENT_BUF_SIZE: usize = 256;
const MAX_SCHAR_SIZE: usize = 32;
const NO_SCREEN: i32 = 2;
const CHAN_STDIO: u64 = 1;
/// Bounds-checked Safe Rust MessagePack writer over a mutable byte slice.
struct MpackWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> MpackWriter<'a> {
    #[inline]
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    #[inline]
    const fn written(&self) -> usize {
        self.pos
    }

    #[inline]
    fn write_byte(&mut self, value: u8) {
        self.buf[self.pos] = value;
        self.pos += 1;
    }

    #[inline]
    fn write_u16_be(&mut self, value: u16) {
        self.buf[self.pos..self.pos + 2].copy_from_slice(&value.to_be_bytes());
        self.pos += 2;
    }

    #[inline]
    fn write_array_header(&mut self, len: u32) {
        if len < 16 {
            self.write_byte(0x90 | len as u8);
        } else if len < 65536 {
            self.write_byte(0xdc);
            self.write_u16_be(len as u16);
        } else {
            self.write_byte(0xdd);
            self.buf[self.pos..self.pos + 4].copy_from_slice(&len.to_be_bytes());
            self.pos += 4;
        }
    }

    #[inline]
    fn write_uint(&mut self, value: u32) {
        let mut encoded = [0u8; 9];
        let len = packer::encode_uint(value, &mut encoded);
        self.buf[self.pos..self.pos + len].copy_from_slice(&encoded[..len]);
        self.pos += len;
    }

    #[inline]
    fn write_bool(&mut self, value: bool) {
        self.write_byte(if value { 0xc3 } else { 0xc2 });
    }

    /// Writes a 16-bit dynamic array header (`0xdc` + 2-byte placeholder) and
    /// returns the byte offset of the 2-byte length slot so it can be patched later.
    #[inline]
    fn write_dynamic_array16(&mut self) -> usize {
        self.write_byte(0xdc);
        let slot_offset = self.pos;
        self.write_u16_be(0xffef);
        slot_offset
    }

    #[inline]
    fn write_fixstr(&mut self, bytes: &[u8]) {
        debug_assert!(bytes.len() < 32);
        self.write_byte(0xa0 | bytes.len() as u8);
        if !bytes.is_empty() {
            self.buf[self.pos..self.pos + bytes.len()].copy_from_slice(bytes);
            self.pos += bytes.len();
        }
    }

    /// Writes a `grid_line` 5-element header `[grid, row, col, <dynamic cells>, ...]`
    /// and returns the byte offset of the 16-bit cells-array length slot.
    #[inline]
    fn write_grid_line_header(&mut self, grid: u32, row: u32, col: u32) -> usize {
        self.write_array_header(5);
        self.write_uint(grid);
        self.write_uint(row);
        self.write_uint(col);
        self.write_dynamic_array16()
    }

    /// Writes a clear-space cell tuple `[" ", attr, repeat]`.
    #[inline]
    fn write_clear_chunk(&mut self, attr: u32, repeat: u32) {
        self.write_array_header(3);
        self.write_fixstr(b" ");
        self.write_uint(attr);
        self.write_uint(repeat);
    }

    /// Writes an ASCII run tuple `[bytes, attr, 0]` (`rvi_ascii_runs`).
    #[inline]
    fn write_ascii_run(&mut self, bytes: &[u8], attr: u32) {
        self.write_array_header(3);
        self.write_fixstr(bytes);
        self.write_uint(attr);
        self.write_uint(0);
    }
}

/// Patches a 16-bit big-endian length slot in-place.
#[inline]
fn patch_u16_be(slot: &mut [u8; 2], value: u16) {
    *slot = value.to_be_bytes();
}

unsafe fn dynamic(buf: *mut *mut u8) -> *mut u8 {
    // SAFETY: Caller provides `*buf` with at least 3 writable bytes.
    unsafe {
        let start = *buf;
        let mut w = MpackWriter::new(core::slice::from_raw_parts_mut(start, 3));
        let slot_offset = w.write_dynamic_array16();
        *buf = start.add(w.written());
        start.add(slot_offset)
    }
}
unsafe fn small(buf: *mut *mut u8, p: *const u8, n: usize) {
    // SAFETY: Caller provides `*buf` with at least `n + 1` writable bytes and `p` readable for `n`.
    unsafe {
        let start = *buf;
        let bytes = if n == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(p, n)
        };
        let mut w = MpackWriter::new(core::slice::from_raw_parts_mut(start, n + 1));
        w.write_fixstr(bytes);
        *buf = start.add(w.written());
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
use super::helpers::reovim_api_cstr_as_string as borrowed;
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
unsafe fn destroy(ui: *mut RemoteUi) {
    unsafe {
        allocation::reovim_xfree((*ui).packer.start.cast());
        allocation::reovim_xfree((*ui).term_name.cast());
        (*ui).term_name = ptr::null_mut();
        allocation::reovim_xfree(ui.cast())
    }
}
unsafe fn finish_event(ui: *mut RemoteUi) {
    unsafe {
        if !(*ui).current_event.is_null() {
            patch_u16_be(
                &mut *(*ui).calls_pos.cast::<[u8; 2]>(),
                (1 + (*ui).calls) as u16,
            );
            (*ui).current_event = ptr::null();
            (*ui).calls_pos = ptr::null_mut();
            (*ui).calls = 0;
        }
    }
}
unsafe fn alloc(ui: *mut RemoteUi) {
    unsafe {
        let block = allocation::reovim_alloc_block().cast::<u8>();
        (*ui).packer.start = block;
        (*ui).packer.cursor = block;
        (*ui).packer.end = block.add(UI_BUF_SIZE);
    }
}
// Deferred stream callback has no context argument; use the canonical Native allocation owner.
/// # Safety
/// Block is transferred by the canonical stream and belongs to the Native allocation owner.
pub unsafe extern "C" fn reovim_api_ui_release_block(block: *mut c_void) {
    unsafe { allocation::reovim_free_block(block) }
}
unsafe fn flush_buffer(ui: *mut RemoteUi, incomplete: bool) {
    unsafe {
        if (*ui).packer.start.is_null() {
            return;
        }
        let size = position(ui);
        if size == 0 {
            return;
        }
        (*ui).incomplete_event = incomplete;
        finish_event(ui);
        if !(*ui).events_pos.is_null() {
            patch_u16_be(
                &mut *(*ui).events_pos.cast::<[u8; 2]>(),
                (*ui).events as u16,
            );
            (*ui).events = 0;
            (*ui).events_pos = ptr::null_mut();
        }
        let buffer = wstream::reovim_event_wstream_wstream_new_buffer(
            (*ui).packer.start.cast(),
            size,
            1,
            Some(reovim_api_ui_release_block),
        );
        rpc_channel::reovim_rpc_channel_rpc_write_raw((*ui).channel, buffer);
        (*ui).packer.start = ptr::null_mut();
        (*ui).packer.cursor = ptr::null_mut();
        (*ui).flushed_events = true;
        (*ui).pending_cells = 0;
    }
}
unsafe fn prepare(ui: *mut RemoteUi, name: *const u8) {
    unsafe {
        if !(*ui).packer.start.is_null()
            && (position(ui) > UI_BUF_SIZE - EVENT_BUF_SIZE || (*ui).pending_cells >= 500)
        {
            flush_buffer(ui, false);
        }
        if (*ui).packer.start.is_null() {
            alloc(ui);
        }
        if (*ui).current_event.is_null()
            || ((*ui).current_event != name
                && core::ffi::CStr::from_ptr((*ui).current_event.cast()).to_bytes()
                    != core::ffi::CStr::from_ptr(name.cast()).to_bytes())
        {
            let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
            if (*ui).events_pos.is_null() {
                let start = (*ui).packer.cursor;
                let avail = (*ui).packer.end.offset_from(start) as usize;
                let mut w = MpackWriter::new(core::slice::from_raw_parts_mut(start, avail));
                w.write_array_header(3);
                w.write_uint(2);
                w.write_fixstr(b"redraw");
                let events_off = w.write_dynamic_array16();
                (*ui).packer.cursor = start.add(w.written());
                (*ui).events_pos = start.add(events_off);
                debug_assert!((*ui).current_event.is_null());
            }
            finish_event(ui);
            (*ui).current_event = name;
            let start = (*ui).packer.cursor;
            let avail = (*ui).packer.end.offset_from(start) as usize;
            let mut w = MpackWriter::new(core::slice::from_raw_parts_mut(start, avail));
            let calls_off = w.write_dynamic_array16();
            w.write_fixstr(name_bytes);
            (*ui).packer.cursor = start.add(w.written());
            (*ui).calls_pos = start.add(calls_off);
            (*ui).events += 1;
            (*ui).calls = 1;
        } else {
            (*ui).calls += 1;
        }
    }
}
unsafe fn push(ui: *mut RemoteUi, name: *const u8, args: Array) {
    unsafe {
        prepare(ui, name);
        packer::reovim_rpc_mpack_object_array(args, ptr::addr_of_mut!((*ui).packer));
    }
}
unsafe extern "C" fn flush_callback(buffer: *mut packer::Buffer) {
    unsafe {
        let ui = (*buffer).data.cast();
        flush_buffer(ui, true);
        alloc(ui);
    }
}
unsafe fn flush_callback_kernel(buffer: *mut packer::Buffer) {
    unsafe {
        let ui = (*buffer).data.cast();
        flush_buffer(ui, true);
        alloc(ui);
    }
}
unsafe fn grid_clear(ui: *mut RemoteUi, grid: i64) {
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
        push(ui, name.as_ptr().cast(), a);
    }
}
unsafe fn grid_resize(ui: *mut RemoteUi, grid: i64, width: i64, height: i64) {
    unsafe {
        let mut args = [integer(grid), integer(width), integer(height)];
        let (name, a) = if (*ui).extensions[5] {
            (c"grid_resize", borrowed_array(&mut args))
        } else {
            (*ui).client_col = -1;
            (c"resize", borrowed_array(&mut args[1..]))
        };
        push(ui, name.as_ptr().cast(), a);
    }
}
unsafe fn grid_scroll(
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
                ui,
                c"set_scroll_region".as_ptr().cast(),
                borrowed_array(&mut args),
            );
            args[0] = integer(rows);
            push(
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
                ui,
                c"set_scroll_region".as_ptr().cast(),
                borrowed_array(&mut args),
            );
        }
    }
}
unsafe fn colors(
    ui: *mut RemoteUi,
    mut fg: i64,
    mut bg: i64,
    mut sp: i64,
    cterm_fg: i64,
    cterm_bg: i64,
) {
    unsafe {
        if !(*ui).extensions[8] {
            let dark = **crate::startup::globals_retired::p_bg
                .get()
                .cast_const()
                .cast::<*mut u8>()
                == b'd';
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
            ui,
            c"default_colors_set".as_ptr().cast(),
            borrowed_array(&mut args),
        );
        if !(*ui).extensions[5] {
            args[0] = integer(if (*ui).rgb { fg } else { cterm_fg - 1 });
            push(
                ui,
                c"update_fg".as_ptr().cast(),
                borrowed_array(&mut args[..1]),
            );
            args[0] = integer(if (*ui).rgb { bg } else { cterm_bg - 1 });
            push(
                ui,
                c"update_bg".as_ptr().cast(),
                borrowed_array(&mut args[..1]),
            );
            args[0] = integer(if (*ui).rgb { sp } else { -1 });
            push(
                ui,
                c"update_sp".as_ptr().cast(),
                borrowed_array(&mut args[..1]),
            );
        }
    }
}
const fn empty_pair() -> Pair {
    Pair {
        key: String {
            data: ptr::null_mut(),
            size: 0,
        },
        value: Object {
            kind: 0,
            data: ApiData { integer: 0 },
        },
    }
}

const fn empty_arena() -> Arena {
    Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    }
}

fn normalize_ui_extensions(extensions: &mut [bool; 10]) {
    if extensions[7] || extensions[6] {
        extensions[5] = true;
    }
    if extensions[4] {
        extensions[5] = true;
        extensions[0] = true;
    }
}

const fn should_activate_wildmenu(grid_id: i64, ext_popupmenu: bool) -> bool {
    grid_id == -1 || !ext_popupmenu
}

unsafe fn attr_define(ui: *mut RemoteUi, id: i64, rgb: HlAttrs, _cterm: HlAttrs, info: Array) {
    // SAFETY: Caller supplies a valid `RemoteUi` pointer and live `Array`.
    unsafe {
        if !(*ui).extensions[5] {
            return;
        }
        let mut rgb_items = [empty_pair(); 24];
        let mut cterm_items = [empty_pair(); 24];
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
        highlight::dictionary::hlattrs2dict(&mut rd, ptr::null_mut(), rgb, true, false);
        highlight::dictionary::hlattrs2dict(&mut cd, ptr::null_mut(), rgb, false, false);
        if rgb.url >= 0 {
            put(
                &mut rd,
                c"url",
                object_string(borrowed(highlight::hl_get_url(rgb.url as u32))),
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
            ui,
            c"hl_attr_define".as_ptr().cast(),
            borrowed_array(&mut args),
        );
    }
}
unsafe fn highlight_set(ui: *mut RemoteUi, id: i32) {
    // SAFETY: Caller supplies a valid `RemoteUi` pointer.
    unsafe {
        if (*ui).highlight == id {
            return;
        }
        (*ui).highlight = id;
        let mut items = [empty_pair(); 24];
        let mut d = Dict {
            size: 0,
            capacity: 24,
            items: items.as_mut_ptr(),
        };
        highlight::dictionary::hlattrs2dict(
            &mut d,
            ptr::null_mut(),
            highlight::syn_attr2entry(id),
            (*ui).rgb,
            false,
        );
        let mut args = [object_dict(d)];
        push(
            ui,
            c"highlight_set".as_ptr().cast(),
            borrowed_array(&mut args),
        );
    }
}
unsafe fn cursor(ui: *mut RemoteUi, row: i64, col: i64) {
    unsafe {
        if (*ui).client_row == row && (*ui).client_col == col {
            return;
        }
        (*ui).client_row = row;
        (*ui).client_col = col;
        let mut args = [integer(row), integer(col)];
        push(
            ui,
            c"cursor_goto".as_ptr().cast(),
            borrowed_array(&mut args),
        );
    }
}
unsafe fn grid_cursor(ui: *mut RemoteUi, grid: i64, row: i64, col: i64) {
    unsafe {
        if (*ui).extensions[5] {
            let mut args = [integer(grid), integer(row), integer(col)];
            push(
                ui,
                c"grid_cursor_goto".as_ptr().cast(),
                borrowed_array(&mut args),
            );
        } else {
            (*ui).cursor_row = row;
            (*ui).cursor_col = col;
            cursor(ui, row, col);
        }
    }
}
unsafe fn put_cell(ui: *mut RemoteUi, cell: *const u8) {
    unsafe {
        (*ui).client_col += 1;
        let mut args = [object_string(borrowed(cell))];
        push(ui, c"put".as_ptr().cast(), borrowed_array(&mut args));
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

impl LineEncoder {
    unsafe fn put(&mut self, ui: *mut RemoteUi, element: Element) {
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
                let start = (*ui).packer.cursor;
                let avail = (*ui).packer.end.offset_from(start) as usize;
                let mut w = MpackWriter::new(core::slice::from_raw_parts_mut(start, avail));
                if self.was_space {
                    self.nelem += 1;
                    (*ui).pending_cells += 1;
                    w.write_clear_chunk(self.clear_attr as u32, 0);
                }
                patch_u16_be(&mut *self.lenpos.cast::<[u8; 2]>(), self.nelem as u16);
                w.write_bool(false);
                (*ui).packer.cursor = start.add(w.written());
                flush_buffer(ui, false);
                prepare(ui, c"grid_line".as_ptr().cast());
                let col = self.start.wrapping_add(first as u32);
                let hdr_start = (*ui).packer.cursor;
                let hdr_avail = (*ui).packer.end.offset_from(hdr_start) as usize;
                let mut hw =
                    MpackWriter::new(core::slice::from_raw_parts_mut(hdr_start, hdr_avail));
                let len_off = hw.write_grid_line_header(self.grid, self.row, col);
                (*ui).packer.cursor = hdr_start.add(hw.written());
                self.lenpos = hdr_start.add(len_off);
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
                    let start = (*ui).packer.cursor;
                    let avail = (*ui).packer.end.offset_from(start) as usize;
                    let mut w = MpackWriter::new(core::slice::from_raw_parts_mut(start, avail));
                    w.write_array_header(size);
                    let size_byte = start.add(w.written());
                    let mut adv = size_byte.add(1);
                    let len = grid::schar_get_adv(&raw mut adv, cell);
                    *size_byte = 0xa0 | len as u8;
                    let rest_avail = (*ui).packer.end.offset_from(adv) as usize;
                    let mut tail =
                        MpackWriter::new(core::slice::from_raw_parts_mut(adv, rest_avail));
                    if size >= 2 {
                        tail.write_uint(attr as u32);
                        if size >= 3 {
                            tail.write_uint(repeat);
                        }
                    }
                    (*ui).packer.cursor = adv.add(tail.written());
                    (*ui).pending_cells += repeat.min(2) as usize;
                    self.last_hl = attr;
                    self.was_space = cell == SPACE_SCHAR;
                }
                Element::Run(run) => {
                    let start = (*ui).packer.cursor;
                    let avail = (*ui).packer.end.offset_from(start) as usize;
                    let mut w = MpackWriter::new(core::slice::from_raw_parts_mut(start, avail));
                    w.write_ascii_run(&run.bytes[..run.len], run.attr as u32);
                    (*ui).packer.cursor = start.add(w.written());
                    (*ui).pending_cells += run.len;
                    self.last_hl = run.attr;
                    self.was_space = run.bytes[run.len - 1] == b' ';
                }
            }
        }
    }
}

unsafe fn raw_line(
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
        let ncells = (end - start).max(0) as usize;
        let chunk_slice = if ncells == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(chunk, ncells)
        };
        let attrs_slice = if ncells == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(attrs, ncells)
        };
        if (*ui).extensions[5] {
            prepare(ui, c"grid_line".as_ptr().cast());
            let hdr_start = (*ui).packer.cursor;
            let hdr_avail = (*ui).packer.end.offset_from(hdr_start) as usize;
            let mut hw = MpackWriter::new(core::slice::from_raw_parts_mut(hdr_start, hdr_avail));
            let len_off = hw.write_grid_line_header(grid as u32, row as u32, start as u32);
            (*ui).packer.cursor = hdr_start.add(hw.written());
            let mut line = LineEncoder {
                grid: grid as u32,
                row: row as u32,
                start: start as u32,
                clear_attr,
                lenpos: hdr_start.add(len_off),
                nelem: 0,
                last_hl: -1,
                was_space: false,
            };
            let ascii_runs = (*ui).ascii_runs;
            let mut run = AsciiRun::default();
            let mut repeat = 0u32;
            for i in 0..ncells {
                repeat += 1;
                if i == ncells - 1
                    || attrs_slice[i] != attrs_slice[i + 1]
                    || chunk_slice[i] != chunk_slice[i + 1]
                {
                    let cell = chunk_slice[i];
                    let attr = attrs_slice[i];
                    if ascii_runs
                        && repeat == 1
                        && let Some(byte) = run_byte(cell)
                    {
                        if run.len > 0 && (run.attr != attr || run.len == ASCII_RUN_MAX) {
                            line.put(ui, Element::Run(&run));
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
                            line.put(ui, Element::Run(&run));
                            run.len = 0;
                        }
                        let first = i + 1 - repeat as usize;
                        line.put(
                            ui,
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
                line.put(ui, Element::Run(&run));
            }
            let tail_start = (*ui).packer.cursor;
            let tail_avail = (*ui).packer.end.offset_from(tail_start) as usize;
            let mut tw = MpackWriter::new(core::slice::from_raw_parts_mut(tail_start, tail_avail));
            if end < clear || line.was_space {
                line.nelem += 1;
                (*ui).pending_cells += 1;
                tw.write_clear_chunk(clear_attr as u32, (clear - end) as u32);
            }
            patch_u16_be(&mut *line.lenpos.cast::<[u8; 2]>(), line.nelem as u16);
            tw.write_bool(flags & 1 != 0);
            (*ui).packer.cursor = tail_start.add(tw.written());
        } else {
            for i in 0..ncells {
                cursor(ui, row, start + i as i64);
                highlight_set(ui, attrs_slice[i]);
                let mut cell = [0u8; 32];
                grid::abi::reovim_grid_schar_get(cell.as_mut_ptr(), chunk_slice[i]);
                put_cell(ui, cell.as_ptr());
                if crate::unicode::reovim_utf_ambiguous(cell.as_ptr(), reovim_unicode_property) {
                    (*ui).client_col = -1;
                }
            }
            if end < clear {
                cursor(ui, row, end);
                highlight_set(ui, clear_attr as i32);
                if clear_attr == 0
                    && clear
                        == *crate::startup::globals_retired::Columns
                            .get()
                            .cast_const()
                            .cast::<i32>() as i64
                {
                    push(ui, c"eol_clear".as_ptr().cast(), helpers::empty_array());
                } else {
                    for _ in end..clear {
                        put_cell(ui, c" ".as_ptr().cast());
                    }
                }
            }
        }
    }
}
unsafe fn flush(ui: *mut RemoteUi) {
    unsafe {
        if (*ui).events > 0 || (*ui).flushed_events {
            if !(*ui).extensions[5] {
                cursor(ui, (*ui).cursor_row, (*ui).cursor_col);
            }
            push(ui, c"flush".as_ptr().cast(), helpers::empty_array());
            flush_buffer(ui, false);
            (*ui).flushed_events = false;
        }
    }
}
unsafe fn ui_send(ui: *mut RemoteUi, content: String) {
    unsafe {
        if !(*ui).stdout_tty {
            return;
        }
        let mut args = [object_string(content)];
        push(ui, c"ui_send".as_ptr().cast(), borrowed_array(&mut args));
    }
}
unsafe fn pending(ui: *mut RemoteUi) {
    unsafe { flush_buffer(ui, false) }
}
unsafe fn contents(ui: *mut RemoteUi, input: Array, a: *mut Arena) -> Array {
    // SAFETY: Caller supplies a valid `RemoteUi`, initialized `Array` of 2-element arrays, and valid `Arena`.
    unsafe {
        let mut out = helpers::arena_array(a, input.size);
        let in_items = if input.size > 0 && !input.items.is_null() {
            slice::from_raw_parts(input.items, input.size)
        } else {
            &[]
        };
        let out_items = if input.size > 0 && !out.items.is_null() {
            slice::from_raw_parts_mut(out.items, input.size)
        } else {
            &mut []
        };
        for (dst, src) in out_items.iter_mut().zip(in_items) {
            let item = src.data.array;
            let item_slice = slice::from_raw_parts(item.items, item.size);
            let attr = item_slice[0].data.integer as i32;
            let mut d = helpers::empty_dict();
            if attr != 0 {
                d = helpers::arena_dict(a, 24);
                highlight::dictionary::hlattrs2dict(
                    &mut d,
                    ptr::null_mut(),
                    highlight::syn_attr2entry(attr),
                    (*ui).rgb,
                    false,
                );
            }
            let entry = helpers::arena_array_from_slice(a, &[object_dict(d), item_slice[1]]);
            *dst = object_array(entry);
        }
        out.size = in_items.len();
        out
    }
}
unsafe fn firstarg(ui: *mut RemoteUi, args: Array, a: *mut Arena) -> Array {
    // SAFETY: Caller supplies a valid `RemoteUi`, non-empty `Array`, and valid `Arena`.
    unsafe {
        let mut out = helpers::arena_array(a, args.size);
        if args.size > 0 && !args.items.is_null() && !out.items.is_null() {
            let src = slice::from_raw_parts(args.items, args.size);
            let dst = slice::from_raw_parts_mut(out.items, args.size);
            dst[0] = object_array(contents(ui, src[0].data.array, a));
            dst[1..].copy_from_slice(&src[1..]);
            out.size = args.size;
        }
        out
    }
}
unsafe fn event(ui: *mut RemoteUi, name: *mut u8, args: Array) {
    // SAFETY: Caller supplies a valid `RemoteUi`, NUL-terminated `name`, and initialized `args`.
    unsafe {
        let mut arena = empty_arena();
        let a = &mut arena;
        let mut translated = false;
        let mut actual_name = name.cast_const();
        let arg_slice = if args.size > 0 && !args.items.is_null() {
            slice::from_raw_parts(args.items, args.size)
        } else {
            &[]
        };
        'translate: {
            let key = CStr::from_ptr(name.cast()).to_bytes();
            if !(*ui).extensions[5] {
                if key == b"cmdline_show" || key == b"cmdline_block_append" {
                    let new = firstarg(ui, args, a);
                    push(ui, name, new);
                    translated = true;
                    break 'translate;
                }
                if key == b"cmdline_block_show" {
                    let block = arg_slice[0].data.array;
                    let mut new = helpers::arena_array(a, block.size);
                    if block.size > 0 && !block.items.is_null() && !new.items.is_null() {
                        let block_items = slice::from_raw_parts(block.items, block.size);
                        let new_items = slice::from_raw_parts_mut(new.items, block.size);
                        for (dst, src) in new_items.iter_mut().zip(block_items) {
                            *dst = object_array(contents(ui, src.data.array, a));
                        }
                        new.size = block.size;
                    }
                    let mut out = [object_array(new)];
                    push(ui, name, borrowed_array(&mut out));
                    translated = true;
                    break 'translate;
                }
            }
            if (*ui).extensions[3] {
                if key == b"popupmenu_show" {
                    (*ui).wildmenu_active =
                        should_activate_wildmenu(arg_slice[4].data.integer, (*ui).extensions[1]);
                    if (*ui).wildmenu_active {
                        let items = arg_slice[0].data.array;
                        let mut new = helpers::arena_array(a, items.size);
                        if items.size > 0 && !items.items.is_null() && !new.items.is_null() {
                            let in_items = slice::from_raw_parts(items.items, items.size);
                            let out_items = slice::from_raw_parts_mut(new.items, items.size);
                            for (dst, src) in out_items.iter_mut().zip(in_items) {
                                *dst = *src.data.array.items;
                            }
                            new.size = items.size;
                        }
                        let mut out = [object_array(new)];
                        push(
                            ui,
                            c"wildmenu_show".as_ptr().cast(),
                            borrowed_array(&mut out),
                        );
                        if arg_slice[1].data.integer != -1 {
                            out[0] = arg_slice[1];
                            push(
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
            push(ui, actual_name, args);
        }
        if translated {
            let memory = allocation::reovim_arena_finish(a);
            allocation::reovim_arena_mem_free(memory);
        }
    }
}
macro_rules! export {($symbol:ident,$f:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Actual Native UI/argument storage and immutable Host remain valid through the call.
 pub unsafe fn $symbol($($arg:$ty),*)->$ret{unsafe{$f($($arg),*)}}
};}
macro_rules! export_c {($symbol:ident,$f:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Actual Native UI/argument storage and immutable Host remain valid through the call.
pub unsafe fn $symbol($($arg:$ty),*)->$ret{unsafe{$f($($arg),*)}}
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
unsafe fn lookup(id: u64, e: *mut crate::decoration::ApiError) -> *mut RemoteUi {
    let ui = CONNECTED_UIS
        .with_borrow(|reg| reg.get(id))
        .unwrap_or(ptr::null_mut());
    if ui.is_null() && !e.is_null() {
        let text = format!("UI not attached to channel: {}", id as i64);
        // SAFETY: Caller passes a valid writable `ApiError` pointer.
        unsafe { helpers::set_error(e, 0, text.as_bytes()) };
    }
    ui
}
unsafe fn disconnect(id: u64, e: *mut crate::decoration::ApiError, error_exit: bool) {
    unsafe {
        let ui = lookup(id, e);
        if ui.is_null() {
            return;
        }
        if error_exit {
            let mut args = [integer(0)];
            push(ui, c"error_exit".as_ptr().cast(), borrowed_array(&mut args));
            flush_buffer(ui, false);
        }
        let _ = CONNECTED_UIS.with_borrow_mut(|reg| reg.remove(id));
        crate::ui::reovim_ui_detach_impl(ui.cast(), id);
        let channel = crate::event::channel::find(id);
        if !channel.is_null() {
            let rpc = channel
                .byte_add(crate::event::channel::RPC_OFFSET)
                .cast::<rpc_channel::State>();
            if (*rpc).ui == ui.cast() {
                (*rpc).ui = ptr::null_mut();
            }
        }
        destroy(ui);
    }
}
unsafe fn free_all() {
    let uis = CONNECTED_UIS.with_borrow_mut(ConnectedUiRegistry::drain_all);
    // SAFETY: Caller invokes during shutdown; each stored `RemoteUi` is uniquely owned.
    unsafe {
        for ui in uis {
            destroy(ui);
        }
    }
}
unsafe fn wait() {
    unsafe {
        let r = crate::event::runtime::native_host();
        while crate::ui::reovim_ui_active() == 0 {
            let q: *mut crate::event::multiqueue::Queue = crate::event::loop_state::read(
                crate::startup::globals_retired::main_loop
                    .get()
                    .cast::<c_void>(),
                crate::event::runtime::LOOP_EVENTS,
            );
            if !q.is_null() && !crate::event::multiqueue::reovim_multiqueue_empty(q) {
                crate::event::multiqueue::reovim_multiqueue_process_events(q);
            } else {
                crate::event::loop_state::reovim_event_loop_loop_poll_events(
                    crate::startup::globals_retired::main_loop
                        .get()
                        .cast::<c_void>(),
                    -1,
                );
            }
        }
    }
}
unsafe fn set_option(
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
                    crate::ui::reovim_ui_refresh();
                }
                return;
            }
            b"term_name" => {
                let string = helpers::reovim_api_string_to_cstr(value.data.string);
                crate::options::reovim_set_tty_option(c"term".as_ptr().cast(), string);
                (*ui).term_name = helpers::reovim_api_string_to_cstr(value.data.string);
                return;
            }
            b"term_colors" => {
                *crate::startup::globals_retired::t_colors
                    .get()
                    .cast::<i32>() = value.data.integer as i32;
                (*ui).term_colors = value.data.integer as i32;
                return;
            }
            b"stdin_fd" => {
                if value.data.integer < 0 {
                    helpers::invalid(
                        e,
                        c"stdin_fd".as_ptr().cast(),
                        ptr::null(),
                        value.data.integer,
                        true,
                    );
                    return;
                }
                if *crate::startup::globals_retired::starting
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    != NO_SCREEN
                {
                    helpers::set_error(e, 1, b"stdin_fd can only be used with first attached UI");
                    return;
                }
                reovim_base::editor_globals::set_stdin_fd(value.data.integer as i32);
                return;
            }
            b"stdin_tty" => {
                if (*ui).channel == CHAN_STDIO {
                    reovim_base::editor_globals::set_stdin_isatty(value.data.boolean);
                }
                (*ui).stdin_tty = value.data.boolean;
                return;
            }
            b"stdout_tty" => {
                if (*ui).channel == CHAN_STDIO {
                    reovim_base::editor_globals::set_stdout_isatty(value.data.boolean);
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
                        e,
                        name.data,
                        c"Boolean".as_ptr().cast(),
                        helpers::reovim_api_api_typename(value.kind),
                    );
                    return;
                }
                let enabled = value.data.boolean;
                if !init && i == 5 && enabled != (*ui).extensions[i] {
                    helpers::set_error(e, 1, b"ext_linegrid option cannot be changed");
                }
                (*ui).extensions[i] = enabled;
                if !init {
                    crate::ui::reovim_ui_set_ext_option(ui.cast(), i as i32, enabled);
                }
                return;
            }
        }
        helpers::invalid(e, c"UI option".as_ptr().cast(), name.data, 0, true);
    }
}
unsafe fn attach(
    id: u64,
    width: i64,
    height: i64,
    options: Dict,
    e: *mut crate::decoration::ApiError,
) {
    unsafe {
        if !lookup(id, ptr::null_mut()).is_null() {
            let text = format!("UI already attached to channel: {}", id as i64);
            helpers::set_error(e, 0, text.as_bytes());
            return;
        }
        if !crate::ui::reovim_ui_can_attach_more() {
            helpers::set_error(e, 0, b"Maximum UI count reached");
            return;
        }
        if width <= 0 || height <= 0 {
            helpers::set_error(e, 1, b"Expected width > 0 and height > 0");
            return;
        }
        let ui = allocation::reovim_xcalloc(1, mem::size_of::<RemoteUi>()).cast::<RemoteUi>();
        (*ui).channel = id;
        (*ui).width = width as i32;
        (*ui).height = height as i32;
        (*ui).popup_row = -1.0;
        (*ui).popup_col = -1.0;
        (*ui).rgb = true;
        let opt_items = if options.size > 0 && !options.items.is_null() {
            slice::from_raw_parts(options.items, options.size)
        } else {
            &[]
        };
        for &item in opt_items {
            set_option(ui, true, item.key, item.value, e);
            if (*e).kind != -1 {
                allocation::reovim_xfree(ui.cast());
                return;
            }
        }
        normalize_ui_extensions(&mut (*ui).extensions);
        (*ui).client_col = -1;
        (*ui).packer = packer::Buffer {
            start: ptr::null_mut(),
            cursor: ptr::null_mut(),
            end: ptr::null_mut(),
            data: ui.cast(),
            integer: 0,
            flush: flush_callback,
        };
        CONNECTED_UIS.with_borrow_mut(|reg| reg.insert(id, ui));
        *crate::startup::globals_retired::current_ui
            .get()
            .cast::<u64>() = id;
        crate::ui::reovim_ui_attach_impl(ui.cast(), id);
        let ch = crate::event::channel::find(id);
        if !ch.is_null() {
            (*ch.byte_add(crate::event::channel::RPC_OFFSET)
                .cast::<rpc_channel::State>())
            .ui = ui.cast();
        }
        may_trigger_vim_suspend_resume(false);
    }
}
unsafe fn legacy_attach(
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
unsafe fn focus(id: u64, gained: bool, e: *mut crate::decoration::ApiError) {
    unsafe {
        if lookup(id, e).is_null() {
            return;
        }
        if gained {
            *crate::startup::globals_retired::current_ui
                .get()
                .cast::<u64>() = id;
            may_trigger_vim_suspend_resume(false);
        }
        do_autocmd_focusgained(gained);
    }
}
unsafe fn detach(id: u64, e: *mut crate::decoration::ApiError) {
    unsafe { disconnect(id, e, false) }
}
unsafe fn connect(id: u64, address: *mut u8, e: *mut crate::decoration::ApiError) {
    unsafe {
        let ui = lookup(id, e);
        if ui.is_null() {
            return;
        }
        let mut args = [object_string(borrowed(address))];
        push(ui, c"connect".as_ptr().cast(), borrowed_array(&mut args));
    }
}
unsafe fn stop(_ui: *mut RemoteUi) {}
unsafe fn resize(id: u64, width: i64, height: i64, e: *mut crate::decoration::ApiError) {
    unsafe {
        let ui = lookup(id, e);
        if ui.is_null() {
            return;
        }
        if width <= 0 || height <= 0 {
            helpers::set_error(e, 1, b"Expected width > 0 and height > 0");
            return;
        }
        (*ui).width = width as i32;
        (*ui).height = height as i32;
        crate::ui::reovim_ui_refresh();
    }
}
unsafe fn option(id: u64, name: String, value: Object, e: *mut crate::decoration::ApiError) {
    unsafe {
        let ui = lookup(id, e);
        if !ui.is_null() {
            set_option(ui, false, name, value, e);
        }
    }
}
unsafe fn resize_grid(
    id: u64,
    grid: i64,
    width: i64,
    height: i64,
    e: *mut crate::decoration::ApiError,
) {
    unsafe {
        if lookup(id, e).is_null() {
            return;
        }
        if grid == 1 {
            resize(id, width, height, e);
        } else {
            crate::ui::reovim_ui_grid_resize(grid as i32, width as i32, height as i32, e);
        }
    }
}
unsafe fn popup_height(id: u64, height: i64, e: *mut crate::decoration::ApiError) {
    unsafe {
        let ui = lookup(id, e);
        if ui.is_null() {
            return;
        }
        if height <= 0 {
            helpers::set_error(e, 1, b"Expected pum height > 0");
            return;
        }
        if !(*ui).extensions[1] {
            helpers::set_error(e, 1, b"UI must support the ext_popupmenu option");
            return;
        }
        (*ui).popup_lines = height as i32;
    }
}
unsafe fn popup_bounds(
    id: u64,
    width: f64,
    height: f64,
    row: f64,
    col: f64,
    e: *mut crate::decoration::ApiError,
) {
    unsafe {
        let ui = lookup(id, e);
        if ui.is_null() {
            return;
        }
        if !(*ui).extensions[1] {
            helpers::set_error(e, 1, b"UI must support the ext_popupmenu option");
            return;
        }
        if width <= 0.0 {
            helpers::set_error(e, 1, b"Expected width > 0");
            return;
        } else if height <= 0.0 {
            helpers::set_error(e, 1, b"Expected height > 0");
            return;
        }
        (*ui).popup_row = row;
        (*ui).popup_col = col;
        (*ui).popup_width = width;
        (*ui).popup_height = height;
        (*ui).popup_position = true;
    }
}
unsafe fn broadcast(_id: u64, content: String, _e: *mut crate::decoration::ApiError) {
    unsafe {
        let mut i = 0;
        let mut any = false;
        while let Some(ui) = crate::ui::attached_ui_at(i) {
            ui_send(ui.cast(), content);
            any = true;
            i += 1;
        }
        if any {
            crate::ui::reovim_ui_log(c"ui_send".as_ptr().cast());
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
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $symbol($($arg:$ty),*)->$ret{unsafe{$f($($arg),*)}}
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
        push(ui, name.as_ptr().cast(), args)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpack_writer_array_headers_and_uints() {
        let mut buf = [0u8; 32];
        let mut w = MpackWriter::new(&mut buf);
        w.write_array_header(0);
        w.write_array_header(15);
        w.write_array_header(16);
        w.write_array_header(65536);
        w.write_uint(0);
        w.write_uint(127);
        w.write_uint(128);
        w.write_uint(256);
        w.write_uint(70000);
        w.write_bool(true);
        w.write_bool(false);
        let written = w.written();
        assert_eq!(
            &buf[..written],
            &[
                0x90, // fixarray(0)
                0x9f, // fixarray(15)
                0xdc, 0x00, 0x10, // array16(16)
                0xdd, 0x00, 0x01, 0x00, 0x00, // array32(65536)
                0x00, // fixint(0)
                0x7f, // fixint(127)
                0xcc, 0x80, // uint8(128)
                0xcd, 0x01, 0x00, // uint16(256)
                0xce, 0x00, 0x01, 0x11, 0x70, // uint32(70000)
                0xc3, // true
                0xc2, // false
            ]
        );
    }

    #[test]
    fn mpack_writer_grid_line_clear_and_ascii_run() {
        let mut buf = [0u8; 64];
        let mut w = MpackWriter::new(&mut buf);
        let len_slot = w.write_grid_line_header(1, 2, 3);
        w.write_ascii_run(b"hi", 7);
        w.write_clear_chunk(0, 5);
        w.write_bool(true);
        let written = w.written();
        let slot: &mut [u8; 2] = (&mut buf[len_slot..len_slot + 2]).try_into().unwrap();
        patch_u16_be(slot, 2);
        assert_eq!(
            &buf[..written],
            &[
                0x95, 0x01, 0x02, 0x03, // [grid=1, row=2, col=3,
                0xdc, 0x00, 0x02, // array16(2):
                0x93, 0xa2, b'h', b'i', 0x07, 0x00, // ["hi", 7, 0]
                0x93, 0xa1, b' ', 0x00, 0x05, // [" ", 0, 5]
                0xc3, // wrap=true]
            ]
        );
    }

    #[test]
    fn mpack_writer_fixstr_empty_and_nonempty() {
        let mut buf = [0u8; 16];
        let mut w = MpackWriter::new(&mut buf);
        w.write_fixstr(b"");
        w.write_fixstr(b"redraw");
        let written = w.written();
        assert_eq!(
            &buf[..written],
            &[0xa0, 0xa6, b'r', b'e', b'd', b'r', b'a', b'w']
        );
    }

    #[test]
    fn run_byte_accepts_only_printable_single_byte_ascii() {
        assert_eq!(run_byte(SPACE_SCHAR), Some(b' '));
        assert_eq!(run_byte(u32::from_ne_bytes([b'~', 0, 0, 0])), Some(b'~'));
        assert_eq!(run_byte(u32::from_ne_bytes([0x1f, 0, 0, 0])), None);
        assert_eq!(run_byte(u32::from_ne_bytes([0x7f, 0, 0, 0])), None);
        assert_eq!(run_byte(u32::from_ne_bytes([b'a', 1, 0, 0])), None);
    }

    #[test]
    fn connected_ui_registry_insert_lookup_remove_and_drain() {
        let mut reg = ConnectedUiRegistry::<usize>::new();
        assert_eq!(reg.get(1), None);

        reg.insert(1, 100);
        reg.insert(2, 200);
        assert_eq!(reg.get(1), Some(100));
        assert_eq!(reg.get(2), Some(200));

        assert_eq!(reg.remove(1), Some(100));
        assert_eq!(reg.get(1), None);
        assert_eq!(reg.remove(1), None);

        reg.insert(3, 300);
        let mut drained = reg.drain_all();
        drained.sort_unstable();
        assert_eq!(drained, vec![200, 300]);
        assert_eq!(reg.get(2), None);
        assert_eq!(reg.get(3), None);
    }

    #[test]
    fn ui_extensions_normalization_and_empty_constructors() {
        let mut exts = [false; 10];
        exts[7] = true;
        normalize_ui_extensions(&mut exts);
        assert!(exts[5]);
        assert!(!exts[0]);

        let mut exts = [false; 10];
        exts[4] = true;
        normalize_ui_extensions(&mut exts);
        assert!(exts[5] && exts[0]);

        assert!(should_activate_wildmenu(-1, true));
        assert!(should_activate_wildmenu(1, false));
        assert!(!should_activate_wildmenu(1, true));

        let pair = empty_pair();
        assert!(pair.key.data.is_null() && pair.key.size == 0);
        assert_eq!(pair.value.kind, 0);
        let arena = empty_arena();
        assert!(arena.block.is_null() && arena.position == 0 && arena.size == 0);
    }
}
