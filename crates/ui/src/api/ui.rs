//! Remote redraw serialization owns event grouping and buffer lifetime in Rust.
#![allow(clippy::too_many_arguments)]
use super::helpers;
use crate::{
    allocation,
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
    ptr, slice,
};
use std::{cell::RefCell, collections::HashMap};

/// Fixed-capacity inline buffer for the current batched redraw event name (`< 32` bytes).
#[derive(Clone, Copy)]
struct CurrentEventName {
    len: u8,
    bytes: [u8; 31],
}

impl CurrentEventName {
    const EMPTY: Self = Self {
        len: 0,
        bytes: [0; 31],
    };

    fn as_slice(&self) -> Option<&[u8]> {
        (self.len > 0).then(|| &self.bytes[..usize::from(self.len)])
    }

    fn matches(&self, name: &[u8]) -> bool {
        self.as_slice() == Some(name)
    }

    fn set(&mut self, name: &[u8]) {
        assert!(!name.is_empty() && name.len() <= self.bytes.len());
        self.bytes[..name.len()].copy_from_slice(name);
        self.len = name.len() as u8;
    }

    fn clear(&mut self) {
        self.len = 0;
    }
}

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
    current_event: CurrentEventName,
    events_offset: Option<usize>,
    calls_offset: Option<usize>,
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

impl RemoteUi {
    fn new(channel: u64, width: i32, height: i32) -> Self {
        Self {
            rgb: true,
            override_capabilities: false,
            composed: false,
            extensions: [false; 10],
            width,
            height,
            popup_lines: 0,
            popup_position: false,
            popup_row: -1.0,
            popup_col: -1.0,
            popup_height: 0.0,
            popup_width: 0.0,
            term_name: ptr::null_mut(),
            term_background: ptr::null_mut(),
            term_colors: 0,
            stdin_tty: false,
            stdout_tty: false,
            channel,
            packer: packer::Buffer {
                start: ptr::null_mut(),
                cursor: ptr::null_mut(),
                end: ptr::null_mut(),
                data: ptr::null_mut(),
                integer: 0,
                flush: flush_callback,
            },
            current_event: CurrentEventName::EMPTY,
            events_offset: None,
            calls_offset: None,
            events: 0,
            calls: 0,
            flushed_events: false,
            incomplete_event: false,
            pending_cells: 0,
            highlight: 0,
            cursor_row: 0,
            cursor_col: 0,
            client_row: 0,
            client_col: -1,
            wildmenu_active: false,
            ascii_runs: false,
        }
    }

    fn packer_pos(&self) -> usize {
        if self.packer.start.is_null() {
            return 0;
        }
        // SAFETY: `packer.cursor` stays within the `packer.start..=packer.end` allocation.
        unsafe { self.packer.cursor.offset_from(self.packer.start) as usize }
    }

    fn with_packer<R>(&mut self, f: impl FnOnce(&mut MpackWriter<'_>) -> R) -> R {
        debug_assert!(!self.packer.start.is_null());
        let pos = self.packer_pos();
        // SAFETY: Active `packer` block spans `start..end`.
        let buf = unsafe {
            let cap = self.packer.end.offset_from(self.packer.start) as usize;
            slice::from_raw_parts_mut(self.packer.start, cap)
        };
        let mut writer = MpackWriter::at(buf, pos);
        let out = f(&mut writer);
        let new_pos = writer.written();
        // SAFETY: `MpackWriter` bounds-checks all writes within `buf` (`start..end`).
        unsafe {
            self.packer.cursor = self.packer.start.add(new_pos);
        }
        out
    }
}

impl Drop for RemoteUi {
    fn drop(&mut self) {
        // SAFETY: Non-null `packer.start` and `term_name` were allocated for `self` via
        // `reovim_alloc_block` / `reovim_xstrndup` and remain exclusively owned on drop.
        unsafe {
            if !self.packer.start.is_null() {
                allocation::reovim_free_block(self.packer.start.cast());
                self.packer.start = ptr::null_mut();
                self.packer.cursor = ptr::null_mut();
                self.packer.end = ptr::null_mut();
            }
            if !self.term_name.is_null() {
                allocation::reovim_xfree(self.term_name.cast());
                self.term_name = ptr::null_mut();
            }
        }
    }
}

/// Typed handle to an attached `RemoteUi` owned by `CONNECTED_UIS`.
#[derive(Clone, Copy)]
struct OwnedUiPtr(ptr::NonNull<RemoteUi>);

impl OwnedUiPtr {
    const fn as_ptr(self) -> *mut RemoteUi {
        self.0.as_ptr()
    }

    fn into_box(self) -> Box<RemoteUi> {
        // SAFETY: `OwnedUiPtr` was created from `Box::into_raw` in `attach` and removed
        // from `CONNECTED_UIS` before destruction.
        unsafe { Box::from_raw(self.0.as_ptr()) }
    }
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
    static CONNECTED_UIS: RefCell<ConnectedUiRegistry<OwnedUiPtr>> =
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
    fn at(buf: &'a mut [u8], pos: usize) -> Self {
        debug_assert!(pos <= buf.len());
        Self { buf, pos }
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
    fn patch_u16_be_at(&mut self, offset: usize, value: u16) {
        self.buf[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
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

    #[inline]
    fn write_schar(&mut self, cell: u32) {
        let len = grid::schar_len(cell);
        debug_assert!(len < 32);
        self.write_byte(0xa0 | len as u8);
        if len > 0 {
            let written = grid::schar_write_into(cell, &mut self.buf[self.pos..self.pos + len]);
            debug_assert_eq!(written, len);
            self.pos += written;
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

    /// Writes a single `grid_line` cell tuple `[text, attr?, repeat?]`.
    #[inline]
    fn write_grid_cell(&mut self, cell: u32, attr: i32, repeat: u32, last_hl: i32) {
        let size = if repeat > 1 {
            3
        } else if attr != last_hl {
            2
        } else {
            1
        };
        self.write_array_header(size);
        self.write_schar(cell);
        if size >= 2 {
            self.write_uint(attr as u32);
            if size >= 3 {
                self.write_uint(repeat);
            }
        }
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

const fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}

const fn boolean_object(b: bool) -> Object {
    Object {
        kind: 1,
        data: ApiData { boolean: b },
    }
}

const fn window_object(w: i32) -> Object {
    Object {
        kind: 9,
        data: ApiData { integer: w as i64 },
    }
}

const fn object_array(a: Array) -> Object {
    Object {
        kind: 5,
        data: ApiData { array: a },
    }
}

const fn object_dict(d: Dict) -> Object {
    Object {
        kind: 6,
        data: ApiData { dict: d },
    }
}

const fn object_string(s: String) -> Object {
    Object {
        kind: 4,
        data: ApiData { string: s },
    }
}

#[inline]
const fn api_string(s: &CStr) -> String {
    String {
        data: s.as_ptr().cast_mut().cast(),
        size: s.count_bytes(),
    }
}

#[inline]
const fn api_string_bytes(bytes: &[u8]) -> String {
    String {
        data: bytes.as_ptr().cast_mut().cast(),
        size: bytes.len(),
    }
}

#[inline]
fn borrowed_array(values: &mut [Object]) -> Array {
    Array {
        size: values.len(),
        capacity: values.len(),
        items: values.as_mut_ptr(),
    }
}

fn finish_event(ui: &mut RemoteUi) {
    if ui.current_event.as_slice().is_some() {
        if let Some(calls_off) = ui.calls_offset.take() {
            let count = (1 + ui.calls) as u16;
            ui.with_packer(|w| w.patch_u16_be_at(calls_off, count));
        }
        ui.current_event.clear();
        ui.calls = 0;
    }
}

fn alloc(ui: &mut RemoteUi) {
    // SAFETY: `reovim_alloc_block` returns a `UI_BUF_SIZE`-byte block owned by `ui.packer`.
    unsafe {
        let block = allocation::reovim_alloc_block().cast::<u8>();
        ui.packer.start = block;
        ui.packer.cursor = block;
        ui.packer.end = block.add(UI_BUF_SIZE);
    }
}

// Deferred stream callback has no context argument; use the canonical Native allocation owner.
/// # Safety
/// Block is transferred by the canonical stream and belongs to the Native allocation owner.
pub unsafe extern "C" fn reovim_api_ui_release_block(block: *mut c_void) {
    // SAFETY: `block` was allocated by `reovim_alloc_block` and transferred to wstream.
    unsafe { allocation::reovim_free_block(block) }
}

fn flush_buffer(ui: &mut RemoteUi, incomplete: bool) {
    let size = ui.packer_pos();
    if size == 0 {
        return;
    }
    ui.incomplete_event = incomplete;
    finish_event(ui);
    if let Some(events_off) = ui.events_offset.take() {
        let events = ui.events as u16;
        ui.events = 0;
        ui.with_packer(|w| w.patch_u16_be_at(events_off, events));
    }
    // SAFETY: `packer.start` is a `UI_BUF_SIZE` block allocated via `reovim_alloc_block` with `size`
    // bytes written; `wstream` takes ownership and releases it via `reovim_api_ui_release_block`.
    unsafe {
        let buffer = wstream::reovim_event_wstream_wstream_new_buffer(
            ui.packer.start.cast(),
            size,
            1,
            Some(reovim_api_ui_release_block),
        );
        rpc_channel::reovim_rpc_channel_rpc_write_raw(ui.channel, buffer);
    }
    ui.packer.start = ptr::null_mut();
    ui.packer.cursor = ptr::null_mut();
    ui.packer.end = ptr::null_mut();
    ui.flushed_events = true;
    ui.pending_cells = 0;
}

fn prepare(ui: &mut RemoteUi, name: &CStr) {
    if !ui.packer.start.is_null()
        && (ui.packer_pos() > UI_BUF_SIZE - EVENT_BUF_SIZE || ui.pending_cells >= 500)
    {
        flush_buffer(ui, false);
    }
    if ui.packer.start.is_null() {
        alloc(ui);
    }
    let name_bytes = name.to_bytes();
    if !ui.current_event.matches(name_bytes) {
        if ui.events_offset.is_none() {
            debug_assert!(ui.current_event.as_slice().is_none());
            ui.events_offset = Some(ui.with_packer(|w| {
                w.write_array_header(3);
                w.write_uint(2);
                w.write_fixstr(b"redraw");
                w.write_dynamic_array16()
            }));
        }
        finish_event(ui);
        ui.current_event.set(name_bytes);
        ui.calls_offset = Some(ui.with_packer(|w| {
            let calls_off = w.write_dynamic_array16();
            w.write_fixstr(name_bytes);
            calls_off
        }));
        ui.events += 1;
        ui.calls = 1;
    } else {
        ui.calls += 1;
    }
}

fn push(ui: &mut RemoteUi, name: &CStr, args: Array) {
    prepare(ui, name);
    // SAFETY: `args` is a valid `Array` and `ui.packer` was prepared above.
    unsafe { packer::reovim_rpc_mpack_object_array(args, ptr::addr_of_mut!(ui.packer)) };
}

unsafe extern "C" fn flush_callback(buffer: *mut packer::Buffer) {
    // SAFETY: `buffer.data` points to the owning `RemoteUi` set in `attach`.
    unsafe {
        let ui = &mut *(*buffer).data.cast::<RemoteUi>();
        flush_buffer(ui, true);
        alloc(ui);
    }
}

fn grid_clear(ui: &mut RemoteUi, grid: i64) {
    let mut args = [integer(grid)];
    let (name, a) = if ui.extensions[5] {
        (c"grid_clear", borrowed_array(&mut args))
    } else {
        (c"clear", helpers::empty_array())
    };
    push(ui, name, a);
}

fn grid_resize(ui: &mut RemoteUi, grid: i64, width: i64, height: i64) {
    let mut args = [integer(grid), integer(width), integer(height)];
    let (name, a) = if ui.extensions[5] {
        (c"grid_resize", borrowed_array(&mut args))
    } else {
        ui.client_col = -1;
        (c"resize", borrowed_array(&mut args[1..]))
    };
    push(ui, name, a);
}

fn grid_scroll(
    ui: &mut RemoteUi,
    grid: i64,
    top: i64,
    bottom: i64,
    left: i64,
    right: i64,
    rows: i64,
    cols: i64,
) {
    if ui.extensions[5] {
        let mut args = [
            integer(grid),
            integer(top),
            integer(bottom),
            integer(left),
            integer(right),
            integer(rows),
            integer(cols),
        ];
        push(ui, c"grid_scroll", borrowed_array(&mut args));
    } else {
        let mut args = [
            integer(top),
            integer(bottom - 1),
            integer(left),
            integer(right - 1),
        ];
        push(ui, c"set_scroll_region", borrowed_array(&mut args));
        args[0] = integer(rows);
        push(ui, c"scroll", borrowed_array(&mut args[..1]));
        args = [
            integer(0),
            integer((ui.height - 1) as i64),
            integer(0),
            integer((ui.width - 1) as i64),
        ];
        push(ui, c"set_scroll_region", borrowed_array(&mut args));
    }
}

fn colors(ui: &mut RemoteUi, mut fg: i64, mut bg: i64, mut sp: i64, cterm_fg: i64, cterm_bg: i64) {
    if !ui.extensions[8] {
        // SAFETY: `p_bg` is a main-thread NUL-terminated global option string ("dark"/"light").
        let dark = unsafe {
            let p_bg_ptr = *crate::startup::globals_retired::p_bg
                .get()
                .cast_const()
                .cast::<*const u8>();
            !p_bg_ptr.is_null() && *p_bg_ptr == b'd'
        };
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
    push(ui, c"default_colors_set", borrowed_array(&mut args));
    if !ui.extensions[5] {
        args[0] = integer(if ui.rgb { fg } else { cterm_fg - 1 });
        push(ui, c"update_fg", borrowed_array(&mut args[..1]));
        args[0] = integer(if ui.rgb { bg } else { cterm_bg - 1 });
        push(ui, c"update_bg", borrowed_array(&mut args[..1]));
        args[0] = integer(if ui.rgb { sp } else { -1 });
        push(ui, c"update_sp", borrowed_array(&mut args[..1]));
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

fn fill_hlattrs_dict(
    attrs: HlAttrs,
    rgb: bool,
    url: Option<String>,
    items: &mut [Pair; 24],
) -> Dict {
    let mut size = 0;
    if let Some(url) = url {
        items[0] = Pair {
            key: api_string(c"url"),
            value: object_string(url),
        };
        size = 1;
    }
    let mut dict = Dict {
        size,
        capacity: items.len(),
        items: items.as_mut_ptr(),
    };
    // SAFETY: `items` provides 24-pair capacity required by `hlattrs2dict`.
    unsafe {
        highlight::dictionary::hlattrs2dict(&mut dict, ptr::null_mut(), attrs, rgb, false);
    }
    dict
}

pub(crate) fn attr_define(ui: &mut RemoteUi, id: i64, rgb: HlAttrs, _cterm: HlAttrs, info: Array) {
    if !ui.extensions[5] {
        return;
    }
    let mut rgb_items = [empty_pair(); 24];
    let mut cterm_items = [empty_pair(); 24];
    let url = if rgb.url >= 0 {
        // SAFETY: `rgb.url >= 0` is a live URL-table index returning a NUL-terminated string.
        let url_cstr = unsafe { CStr::from_ptr(highlight::hl_get_url(rgb.url as u32).cast()) };
        Some(api_string(url_cstr))
    } else {
        None
    };
    let rd = fill_hlattrs_dict(rgb, true, url, &mut rgb_items);
    let cd = fill_hlattrs_dict(rgb, false, None, &mut cterm_items);
    let mut args = [
        integer(id),
        object_dict(rd),
        object_dict(cd),
        object_array(if ui.extensions[7] {
            info
        } else {
            helpers::empty_array()
        }),
    ];
    push(ui, c"hl_attr_define", borrowed_array(&mut args));
}

fn fill_hlattrs_dict_by_id(id: i32, rgb: bool, items: &mut [Pair; 24]) -> Dict {
    // SAFETY: `syn_attr2entry` reads the main-thread highlight attribute table by ID.
    let attrs = unsafe { highlight::syn_attr2entry(id) };
    fill_hlattrs_dict(attrs, rgb, None, items)
}

fn highlight_set(ui: &mut RemoteUi, id: i32) {
    if ui.highlight == id {
        return;
    }
    ui.highlight = id;
    let mut items = [empty_pair(); 24];
    let d = fill_hlattrs_dict_by_id(id, ui.rgb, &mut items);
    let mut args = [object_dict(d)];
    push(ui, c"highlight_set", borrowed_array(&mut args));
}

fn cursor(ui: &mut RemoteUi, row: i64, col: i64) {
    if ui.client_row == row && ui.client_col == col {
        return;
    }
    ui.client_row = row;
    ui.client_col = col;
    let mut args = [integer(row), integer(col)];
    push(ui, c"cursor_goto", borrowed_array(&mut args));
}

fn grid_cursor(ui: &mut RemoteUi, grid: i64, row: i64, col: i64) {
    if ui.extensions[5] {
        let mut args = [integer(grid), integer(row), integer(col)];
        push(ui, c"grid_cursor_goto", borrowed_array(&mut args));
    } else {
        ui.cursor_row = row;
        ui.cursor_col = col;
        cursor(ui, row, col);
    }
}

fn put_cell_bytes(ui: &mut RemoteUi, cell: &[u8]) {
    ui.client_col += 1;
    let mut args = [object_string(api_string_bytes(cell))];
    push(ui, c"put", borrowed_array(&mut args));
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
    len_offset: usize,
    nelem: u32,
    last_hl: i32,
    was_space: bool,
}

impl LineEncoder {
    fn put(&mut self, ui: &mut RemoteUi, element: Element) {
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
        if UI_BUF_SIZE - ui.packer_pos() < 2 * (1 + 2 + payload + 5 + 5) + 1
            || ui.pending_cells >= 500
        {
            let clear_attr = self.clear_attr as u32;
            let len_offset = self.len_offset;
            let was_space = self.was_space;
            if was_space {
                self.nelem += 1;
                ui.pending_cells += 1;
            }
            let nelem = self.nelem as u16;
            ui.with_packer(|w| {
                if was_space {
                    w.write_clear_chunk(clear_attr, 0);
                }
                w.patch_u16_be_at(len_offset, nelem);
                w.write_bool(false);
            });
            flush_buffer(ui, false);
            prepare(ui, c"grid_line");
            let col = self.start.wrapping_add(first as u32);
            let grid = self.grid;
            let row = self.row;
            self.len_offset = ui.with_packer(|w| w.write_grid_line_header(grid, row, col));
            self.nelem = 0;
            self.last_hl = -1;
        }
        self.nelem += 1;
        match element {
            Element::Cell {
                cell, attr, repeat, ..
            } => {
                let last_hl = self.last_hl;
                ui.with_packer(|w| w.write_grid_cell(cell, attr, repeat, last_hl));
                ui.pending_cells += repeat.min(2) as usize;
                self.last_hl = attr;
                self.was_space = cell == SPACE_SCHAR;
            }
            Element::Run(run) => {
                ui.with_packer(|w| w.write_ascii_run(&run.bytes[..run.len], run.attr as u32));
                ui.pending_cells += run.len;
                self.last_hl = run.attr;
                self.was_space = run.bytes[run.len - 1] == b' ';
            }
        }
    }
}

fn raw_line(
    ui: &mut RemoteUi,
    grid: i64,
    row: i64,
    start: i64,
    end: i64,
    clear: i64,
    clear_attr: i64,
    flags: i32,
    chunk_slice: &[u32],
    attrs_slice: &[i32],
) {
    const { assert!(MAX_SCHAR_SIZE - 1 < 32) };
    let ncells = chunk_slice.len();
    if ui.extensions[5] {
        prepare(ui, c"grid_line");
        let len_offset =
            ui.with_packer(|w| w.write_grid_line_header(grid as u32, row as u32, start as u32));
        let mut line = LineEncoder {
            grid: grid as u32,
            row: row as u32,
            start: start as u32,
            clear_attr,
            len_offset,
            nelem: 0,
            last_hl: -1,
            was_space: false,
        };
        let ascii_runs = ui.ascii_runs;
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
        let needs_clear = end < clear || line.was_space;
        if needs_clear {
            line.nelem += 1;
            ui.pending_cells += 1;
        }
        let nelem = line.nelem as u16;
        let len_offset = line.len_offset;
        ui.with_packer(|w| {
            if needs_clear {
                w.write_clear_chunk(clear_attr as u32, (clear - end) as u32);
            }
            w.patch_u16_be_at(len_offset, nelem);
            w.write_bool(flags & 1 != 0);
        });
    } else {
        for (i, (&cell_schar, &attr)) in chunk_slice.iter().zip(attrs_slice).enumerate() {
            cursor(ui, row, start + i as i64);
            highlight_set(ui, attr);
            let mut cell = [0u8; MAX_SCHAR_SIZE];
            let len = grid::schar_write_into(cell_schar, &mut cell);
            put_cell_bytes(ui, &cell[..len]);
            if crate::unicode::utf_ambiguous_slice(&cell[..len], |c| reovim_unicode_property(c)) {
                ui.client_col = -1;
            }
        }
        if end < clear {
            cursor(ui, row, end);
            highlight_set(ui, clear_attr as i32);
            if clear_attr == 0 && clear == crate::value::window::host::columns_val() as i64 {
                push(ui, c"eol_clear", helpers::empty_array());
            } else {
                for _ in end..clear {
                    put_cell_bytes(ui, b" ");
                }
            }
        }
    }
}

fn flush(ui: &mut RemoteUi) {
    if ui.events > 0 || ui.flushed_events {
        if !ui.extensions[5] {
            cursor(ui, ui.cursor_row, ui.cursor_col);
        }
        push(ui, c"flush", helpers::empty_array());
        flush_buffer(ui, false);
        ui.flushed_events = false;
    }
}

fn ui_send(ui: &mut RemoteUi, content: String) {
    if !ui.stdout_tty {
        return;
    }
    let mut args = [object_string(content)];
    push(ui, c"ui_send", borrowed_array(&mut args));
}

pub(crate) fn pending(ui: &mut RemoteUi) {
    flush_buffer(ui, false)
}

/// Keeps Vec/Box backing buffers alive synchronously while `push` serializes translated events.
#[derive(Default)]
struct TranslatedScratch {
    dicts: Vec<Vec<Pair>>,
    pairs: Vec<Vec<Object>>,
    arrays: Vec<Vec<Object>>,
}

impl TranslatedScratch {
    fn alloc_hl_dict(&mut self, attr: i32, rgb: bool) -> Dict {
        if attr == 0 {
            return helpers::empty_dict();
        }
        self.dicts.push(vec![empty_pair(); 24]);
        let items: &mut [Pair; 24] = self
            .dicts
            .last_mut()
            .expect("pushed dict backing")
            .as_mut_slice()
            .try_into()
            .expect("24 pairs");
        fill_hlattrs_dict_by_id(attr, rgb, items)
    }

    fn alloc_pair_array(&mut self, a: Object, b: Object) -> Array {
        self.pairs.push(vec![a, b]);
        let pair = self.pairs.last_mut().expect("pushed pair backing");
        Array {
            size: 2,
            capacity: 2,
            items: pair.as_mut_ptr(),
        }
    }

    fn alloc_array(&mut self, items: Vec<Object>) -> Array {
        if items.is_empty() {
            return helpers::empty_array();
        }
        self.arrays.push(items);
        let stored = self.arrays.last_mut().expect("pushed array backing");
        Array {
            size: stored.len(),
            capacity: stored.capacity(),
            items: stored.as_mut_ptr(),
        }
    }
}

fn build_cmdline_contents(
    entries: &[(i32, Object)],
    rgb: bool,
    scratch: &mut TranslatedScratch,
) -> Array {
    let mut out = Vec::with_capacity(entries.len());
    for &(attr, text) in entries {
        let d = scratch.alloc_hl_dict(attr, rgb);
        let entry = scratch.alloc_pair_array(object_dict(d), text);
        out.push(object_array(entry));
    }
    scratch.alloc_array(out)
}

enum DecodedEvent<'a> {
    CmdlineFirstArg {
        name: &'a CStr,
        chunks: Vec<(i32, Object)>,
        rest: Vec<Object>,
        empty_args: bool,
    },
    CmdlineBlockShow {
        name: &'a CStr,
        blocks: Vec<Vec<(i32, Object)>>,
    },
    WildmenuShow {
        items: Vec<Object>,
        selected_obj: Object,
        selected: i64,
    },
    PopupmenuGridInactive,
    Passthrough {
        name: &'a CStr,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IncomingEventAction {
    CmdlineFirstArg,
    CmdlineBlockShow,
    PopupmenuShow,
    PassthroughStatic(&'static CStr),
    PassthroughIncoming,
}

const fn classify_incoming_event(
    key: &[u8],
    ext_linegrid: bool,
    ext_wildmenu: bool,
    wildmenu_active: bool,
) -> IncomingEventAction {
    if !ext_linegrid {
        if matches!(key, b"cmdline_show" | b"cmdline_block_append") {
            return IncomingEventAction::CmdlineFirstArg;
        }
        if matches!(key, b"cmdline_block_show") {
            return IncomingEventAction::CmdlineBlockShow;
        }
    }
    if ext_wildmenu {
        if matches!(key, b"popupmenu_show") {
            return IncomingEventAction::PopupmenuShow;
        }
        if wildmenu_active && matches!(key, b"popupmenu_select") {
            return IncomingEventAction::PassthroughStatic(c"wildmenu_select");
        }
        if wildmenu_active && matches!(key, b"popupmenu_hide") {
            return IncomingEventAction::PassthroughStatic(c"wildmenu_hide");
        }
    }
    IncomingEventAction::PassthroughIncoming
}

fn decode_incoming_event(
    name: *mut u8,
    args: Array,
    ext_linegrid: bool,
    ext_wildmenu: bool,
    ext_popupmenu: bool,
    wildmenu_active: bool,
) -> DecodedEvent<'static> {
    // SAFETY: Caller supplies a NUL-terminated static or live `name` and initialized `args`.
    unsafe {
        let name_cstr = CStr::from_ptr(name.cast());
        let action = classify_incoming_event(
            name_cstr.to_bytes(),
            ext_linegrid,
            ext_wildmenu,
            wildmenu_active,
        );
        let arg_slice = if args.size > 0 && !args.items.is_null() {
            slice::from_raw_parts(args.items, args.size)
        } else {
            &[]
        };
        let decode_chunks = |arr: Array| -> Vec<(i32, Object)> {
            if arr.size == 0 || arr.items.is_null() {
                return Vec::new();
            }
            let in_items = slice::from_raw_parts(arr.items, arr.size);
            let mut chunks = Vec::with_capacity(in_items.len());
            for src in in_items {
                let item = src.data.array;
                if item.size >= 2 && !item.items.is_null() {
                    let item_slice = slice::from_raw_parts(item.items, item.size);
                    chunks.push((item_slice[0].data.integer as i32, item_slice[1]));
                }
            }
            chunks
        };

        match action {
            IncomingEventAction::CmdlineFirstArg => {
                if arg_slice.is_empty() {
                    DecodedEvent::CmdlineFirstArg {
                        name: name_cstr,
                        chunks: Vec::new(),
                        rest: Vec::new(),
                        empty_args: true,
                    }
                } else {
                    DecodedEvent::CmdlineFirstArg {
                        name: name_cstr,
                        chunks: decode_chunks(arg_slice[0].data.array),
                        rest: arg_slice[1..].to_vec(),
                        empty_args: false,
                    }
                }
            }
            IncomingEventAction::CmdlineBlockShow => {
                let block = arg_slice[0].data.array;
                let mut blocks = Vec::with_capacity(block.size);
                if block.size > 0 && !block.items.is_null() {
                    for src in slice::from_raw_parts(block.items, block.size) {
                        blocks.push(decode_chunks(src.data.array));
                    }
                }
                DecodedEvent::CmdlineBlockShow {
                    name: name_cstr,
                    blocks,
                }
            }
            IncomingEventAction::PopupmenuShow => {
                if should_activate_wildmenu(arg_slice[4].data.integer, ext_popupmenu) {
                    let items = arg_slice[0].data.array;
                    let mut out_items = Vec::with_capacity(items.size);
                    if items.size > 0 && !items.items.is_null() {
                        for src in slice::from_raw_parts(items.items, items.size) {
                            let item = src.data.array;
                            if item.size > 0 && !item.items.is_null() {
                                out_items.push(*item.items);
                            }
                        }
                    }
                    DecodedEvent::WildmenuShow {
                        items: out_items,
                        selected_obj: arg_slice[1],
                        selected: arg_slice[1].data.integer,
                    }
                } else {
                    DecodedEvent::PopupmenuGridInactive
                }
            }
            IncomingEventAction::PassthroughStatic(static_name) => {
                DecodedEvent::Passthrough { name: static_name }
            }
            IncomingEventAction::PassthroughIncoming => {
                DecodedEvent::Passthrough { name: name_cstr }
            }
        }
    }
}

fn dispatch_decoded_event(ui: &mut RemoteUi, decoded: DecodedEvent<'_>, raw_args: Array) {
    let mut scratch = TranslatedScratch::default();
    match decoded {
        DecodedEvent::CmdlineFirstArg {
            name,
            chunks,
            rest,
            empty_args,
        } => {
            let new_args = if empty_args {
                helpers::empty_array()
            } else {
                let first = object_array(build_cmdline_contents(&chunks, ui.rgb, &mut scratch));
                let mut out = Vec::with_capacity(1 + rest.len());
                out.push(first);
                out.extend_from_slice(&rest);
                scratch.alloc_array(out)
            };
            push(ui, name, new_args);
        }
        DecodedEvent::CmdlineBlockShow { name, blocks } => {
            let mut new_blocks = Vec::with_capacity(blocks.len());
            for block in &blocks {
                new_blocks.push(object_array(build_cmdline_contents(
                    block,
                    ui.rgb,
                    &mut scratch,
                )));
            }
            let mut out = [object_array(scratch.alloc_array(new_blocks))];
            push(ui, name, borrowed_array(&mut out));
        }
        DecodedEvent::WildmenuShow {
            items,
            selected_obj,
            selected,
        } => {
            ui.wildmenu_active = true;
            let mut out = [object_array(scratch.alloc_array(items))];
            push(ui, c"wildmenu_show", borrowed_array(&mut out));
            if selected != -1 {
                out[0] = selected_obj;
                push(ui, c"wildmenu_select", borrowed_array(&mut out));
            }
        }
        DecodedEvent::PopupmenuGridInactive => {
            ui.wildmenu_active = false;
            push(ui, c"popupmenu_show", raw_args);
        }
        DecodedEvent::Passthrough { name } => {
            push(ui, name, raw_args);
        }
    }
}

pub(crate) fn event(ui: &mut RemoteUi, name: *mut u8, args: Array) {
    let decoded = decode_incoming_event(
        name,
        args,
        ui.extensions[5],
        ui.extensions[3],
        ui.extensions[1],
        ui.wildmenu_active,
    );
    dispatch_decoded_event(ui, decoded, args);
}

fn lookup(id: u64, e: Option<&mut ApiError>) -> Option<OwnedUiPtr> {
    let ui = CONNECTED_UIS.with_borrow(|reg| reg.get(id));
    if ui.is_none()
        && let Some(e) = e
    {
        let text = format!("UI not attached to channel: {}", id as i64);
        helpers::set_error(e, 0, text.as_bytes());
    }
    ui
}

fn with_ui_mut<R>(
    id: u64,
    mut e: Option<&mut ApiError>,
    f: impl FnOnce(&mut RemoteUi, Option<&mut ApiError>) -> R,
) -> Option<R> {
    let mut ui = lookup(id, e.as_deref_mut())?;
    // SAFETY: `lookup` returns an `OwnedUiPtr` live in `CONNECTED_UIS` on the main thread;
    // `f` runs synchronously without destroying the same channel's `RemoteUi`.
    Some(f(unsafe { ui.0.as_mut() }, e))
}

pub(crate) fn disconnect(id: u64, e: Option<&mut ApiError>, error_exit: bool) {
    let Some(owned) = lookup(id, e) else {
        return;
    };
    if error_exit {
        with_ui_mut(id, None, |ui, _| {
            let mut args = [integer(0)];
            push(ui, c"error_exit", borrowed_array(&mut args));
            flush_buffer(ui, false);
        });
    }
    let _ = CONNECTED_UIS.with_borrow_mut(|reg| reg.remove(id));
    let ui_ptr = owned.as_ptr();
    // SAFETY: `ui_ptr` was removed from `CONNECTED_UIS` and remains valid on the main thread until `into_box` drops it.
    unsafe {
        crate::ui::reovim_ui_detach_impl(ui_ptr.cast(), id);
        let channel = crate::event::channel::find(id);
        if !channel.is_null() {
            let rpc = channel
                .byte_add(crate::event::channel::RPC_OFFSET)
                .cast::<rpc_channel::State>();
            if (*rpc).ui == ui_ptr.cast() {
                (*rpc).ui = ptr::null_mut();
            }
        }
    }
    drop(owned.into_box());
}

pub(crate) fn free_all() {
    let uis = CONNECTED_UIS.with_borrow_mut(ConnectedUiRegistry::drain_all);
    for ui in uis {
        drop(ui.into_box());
    }
}

fn wait() {
    while crate::ui::reovim_ui_active() == 0 {
        // SAFETY: Event loop polling runs on the main thread while waiting for UI attach.
        unsafe {
            let main_loop = crate::startup::globals_retired::main_loop
                .get()
                .cast::<c_void>();
            let q: *mut crate::event::multiqueue::Queue =
                crate::event::loop_state::read(main_loop, crate::event::runtime::LOOP_EVENTS);
            if !q.is_null() && !crate::event::multiqueue::reovim_multiqueue_empty(q) {
                crate::event::multiqueue::reovim_multiqueue_process_events(q);
            } else {
                crate::event::loop_state::reovim_event_loop_loop_poll_events(main_loop, -1);
            }
        }
    }
}

const UI_EXT_GLOBAL_COUNT: usize = 5;
const UI_EXT_LINEGRID: usize = 5;
const UI_EXT_TERMCOLORS: usize = 8;

const UI_EXT_NAMES: [&CStr; 10] = [
    c"ext_cmdline",
    c"ext_popupmenu",
    c"ext_tabline",
    c"ext_wildmenu",
    c"ext_messages",
    c"ext_linegrid",
    c"ext_multigrid",
    c"ext_hlstate",
    c"ext_termcolors",
    c"_debug_float",
];

#[derive(Clone, Copy)]
enum UiOptionValue {
    Boolean(bool),
    Integer(i64),
    String(String),
    Other(i32),
}

impl UiOptionValue {
    const fn raw_kind(self) -> i32 {
        match self {
            Self::Boolean(_) => 1,
            Self::Integer(_) => 2,
            Self::String(_) => 4,
            Self::Other(kind) => kind,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiOptionEffect {
    None,
    Refresh,
    SetTermColors(i32),
    EmitExtOption {
        option_name: Option<&'static CStr>,
        enabled: bool,
        reset_default_colors: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiOptionError {
    ExpectKind {
        want: helpers::ApiObjectKind,
        actual_kind: i32,
    },
    InvalidNum {
        key: &'static CStr,
        value: i64,
    },
    Message {
        kind: i32,
        msg: &'static [u8],
    },
    UnknownOption,
}

#[derive(Clone, Copy)]
struct UiOptionOutcome {
    effect: UiOptionEffect,
    term_name: Option<String>,
    error: Option<UiOptionError>,
}

impl core::fmt::Debug for UiOptionOutcome {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("UiOptionOutcome")
            .field("effect", &self.effect)
            .field("term_name", &self.term_name.map(|s| (s.data, s.size)))
            .field("error", &self.error)
            .finish()
    }
}

impl PartialEq for UiOptionOutcome {
    fn eq(&self, other: &Self) -> bool {
        self.effect == other.effect
            && self.term_name.map(|s| (s.data, s.size)) == other.term_name.map(|s| (s.data, s.size))
            && self.error == other.error
    }
}

impl Eq for UiOptionOutcome {}

impl UiOptionOutcome {
    const fn ok(effect: UiOptionEffect) -> Self {
        Self {
            effect,
            term_name: None,
            error: None,
        }
    }

    const fn err(error: UiOptionError) -> Self {
        Self {
            effect: UiOptionEffect::None,
            term_name: None,
            error: Some(error),
        }
    }
}

impl UiOptionValue {
    fn from_object(value: Object) -> Self {
        // SAFETY: Caller supplies a valid `ApiObject` matching its `kind` tag.
        unsafe {
            match helpers::ApiObjectKind::from_raw(value.kind) {
                Some(helpers::ApiObjectKind::Boolean) => Self::Boolean(value.data.boolean),
                Some(helpers::ApiObjectKind::Integer) => Self::Integer(value.data.integer),
                Some(helpers::ApiObjectKind::String) => Self::String(value.data.string),
                _ => Self::Other(value.kind),
            }
        }
    }
}

fn apply_ui_option(
    ui: &mut RemoteUi,
    init: bool,
    key: &[u8],
    value: UiOptionValue,
    starting_screen: impl FnOnce() -> i32,
    set_stdin_fd: impl FnOnce(i32),
) -> UiOptionOutcome {
    let want = match key {
        b"override" | b"rgb" | b"stdin_tty" | b"stdout_tty" | b"rvi_ascii_runs" => {
            Some(helpers::ApiObjectKind::Boolean)
        }
        b"term_name" => Some(helpers::ApiObjectKind::String),
        b"term_colors" | b"stdin_fd" => Some(helpers::ApiObjectKind::Integer),
        _ => None,
    };
    let actual_kind = value.raw_kind();
    if let Some(kind) = want
        && helpers::ApiObjectKind::from_raw(actual_kind) != Some(kind)
    {
        return UiOptionOutcome::err(UiOptionError::ExpectKind {
            want: kind,
            actual_kind,
        });
    }
    match (key, value) {
        (b"override", UiOptionValue::Boolean(b)) => {
            ui.override_capabilities = b;
            return UiOptionOutcome::ok(UiOptionEffect::None);
        }
        (b"rvi_ascii_runs", UiOptionValue::Boolean(b)) => {
            ui.ascii_runs = b;
            return UiOptionOutcome::ok(UiOptionEffect::None);
        }
        (b"rgb", UiOptionValue::Boolean(b)) => {
            ui.rgb = b;
            let effect = if !init && !ui.extensions[5] {
                UiOptionEffect::Refresh
            } else {
                UiOptionEffect::None
            };
            return UiOptionOutcome::ok(effect);
        }
        (b"term_name", UiOptionValue::String(s)) => {
            return UiOptionOutcome {
                effect: UiOptionEffect::None,
                term_name: Some(s),
                error: None,
            };
        }
        (b"term_colors", UiOptionValue::Integer(n)) => {
            ui.term_colors = n as i32;
            return UiOptionOutcome::ok(UiOptionEffect::SetTermColors(n as i32));
        }
        (b"stdin_fd", UiOptionValue::Integer(n)) => {
            if n < 0 {
                return UiOptionOutcome::err(UiOptionError::InvalidNum {
                    key: c"stdin_fd",
                    value: n,
                });
            }
            if starting_screen() != NO_SCREEN {
                return UiOptionOutcome::err(UiOptionError::Message {
                    kind: 1,
                    msg: b"stdin_fd can only be used with first attached UI",
                });
            }
            set_stdin_fd(n as i32);
            return UiOptionOutcome::ok(UiOptionEffect::None);
        }
        (b"stdin_tty", UiOptionValue::Boolean(b)) => {
            if ui.channel == CHAN_STDIO {
                reovim_base::editor_globals::set_stdin_isatty(b);
            }
            ui.stdin_tty = b;
            return UiOptionOutcome::ok(UiOptionEffect::None);
        }
        (b"stdout_tty", UiOptionValue::Boolean(b)) => {
            if ui.channel == CHAN_STDIO {
                reovim_base::editor_globals::set_stdout_isatty(b);
            }
            ui.stdout_tty = b;
            return UiOptionOutcome::ok(UiOptionEffect::None);
        }
        _ => {}
    }
    if let Some(i) = UI_EXT_NAMES.iter().position(|&ext_name| {
        let ext_bytes = ext_name.to_bytes();
        ext_bytes == key || (ext_bytes == b"ext_popupmenu" && key == b"popupmenu_external")
    }) {
        let UiOptionValue::Boolean(enabled) = value else {
            return UiOptionOutcome::err(UiOptionError::ExpectKind {
                want: helpers::ApiObjectKind::Boolean,
                actual_kind,
            });
        };
        let mut error = None;
        if !init && i == UI_EXT_LINEGRID && enabled != ui.extensions[i] {
            error = Some(UiOptionError::Message {
                kind: 1,
                msg: b"ext_linegrid option cannot be changed",
            });
        }
        ui.extensions[i] = enabled;
        let effect = if init {
            UiOptionEffect::None
        } else if i < UI_EXT_GLOBAL_COUNT {
            UiOptionEffect::Refresh
        } else {
            let ext_name = UI_EXT_NAMES[i];
            let option_name =
                (!ext_name.to_bytes().starts_with(b"_") || enabled).then_some(ext_name);
            UiOptionEffect::EmitExtOption {
                option_name,
                enabled,
                reset_default_colors: i == UI_EXT_TERMCOLORS,
            }
        };
        return UiOptionOutcome {
            effect,
            term_name: None,
            error,
        };
    }
    UiOptionOutcome::err(UiOptionError::UnknownOption)
}

fn set_option(
    ui: &mut RemoteUi,
    init: bool,
    name: String,
    value: Object,
    e: &mut ApiError,
) -> bool {
    let key = if name.size == 0 || name.data.is_null() {
        &[]
    } else {
        // SAFETY: Caller supplies a valid `ApiString` with `name.size` readable bytes.
        unsafe { slice::from_raw_parts(name.data, name.size) }
    };
    let opt_val = UiOptionValue::from_object(value);
    let outcome = apply_ui_option(
        ui,
        init,
        key,
        opt_val,
        crate::value::window::host::starting_val,
        reovim_base::editor_globals::set_stdin_fd,
    );
    if let Some(err) = outcome.error {
        match err {
            UiOptionError::ExpectKind { want, actual_kind } => {
                helpers::expect_kind(e, key, want, actual_kind);
            }
            UiOptionError::InvalidNum { key: k, value: n } => {
                helpers::invalid_cstr(e, k, None, n, true);
            }
            UiOptionError::Message { kind, msg } => {
                helpers::set_error(e, kind, msg);
            }
            UiOptionError::UnknownOption => {
                helpers::invalid_cstr(e, c"UI option", Some(key), 0, true);
            }
        }
    }
    if let Some(s) = outcome.term_name {
        // SAFETY: `s` is a valid `ApiString` and `reovim_set_tty_option` runs on the main thread.
        unsafe {
            let string = helpers::string_cstr(s);
            crate::options::reovim_set_tty_option(c"term".as_ptr().cast(), string);
            if !ui.term_name.is_null() {
                allocation::reovim_xfree(ui.term_name.cast());
            }
            ui.term_name = helpers::string_cstr(s);
        }
    }
    match outcome.effect {
        UiOptionEffect::None => false,
        UiOptionEffect::Refresh => true,
        UiOptionEffect::SetTermColors(colors) => {
            // SAFETY: `t_colors` is a main-thread global option integer.
            unsafe {
                *crate::startup::globals_retired::t_colors
                    .get()
                    .cast::<i32>() = colors;
            }
            false
        }
        UiOptionEffect::EmitExtOption {
            option_name,
            enabled,
            reset_default_colors,
        } => {
            if let Some(name) = option_name {
                let mut args = [object_string(api_string(name)), boolean_object(enabled)];
                push(ui, c"option_set", borrowed_array(&mut args));
            }
            if reset_default_colors {
                crate::ui::reovim_ui_default_colors_set();
            }
            false
        }
    }
}

fn attach(id: u64, width: i64, height: i64, options: Dict, e: &mut ApiError) {
    if lookup(id, None).is_some() {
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
    let mut ui = Box::new(RemoteUi::new(id, width as i32, height as i32));
    let opt_items = if options.size > 0 && !options.items.is_null() {
        // SAFETY: Caller supplies an initialized `ApiDict` of `options.size` pairs.
        unsafe { slice::from_raw_parts(options.items, options.size) }
    } else {
        &[]
    };
    for &item in opt_items {
        set_option(&mut ui, true, item.key, item.value, e);
        if e.kind != -1 {
            return;
        }
    }
    normalize_ui_extensions(&mut ui.extensions);
    let ui_ptr = Box::into_raw(ui);
    let owned = OwnedUiPtr(ptr::NonNull::new(ui_ptr).expect("Box::into_raw is non-null"));
    CONNECTED_UIS.with_borrow_mut(|reg| reg.insert(id, owned));
    // SAFETY: `ui_ptr` is owned by `CONNECTED_UIS` and channel attachment runs on the main thread.
    unsafe {
        (*ui_ptr).packer.data = ui_ptr.cast();
        *crate::startup::globals_retired::current_ui
            .get()
            .cast::<u64>() = id;
        crate::ui::reovim_ui_attach_impl(ui_ptr.cast(), id);
        let ch = crate::event::channel::find(id);
        if !ch.is_null() {
            (*ch.byte_add(crate::event::channel::RPC_OFFSET)
                .cast::<rpc_channel::State>())
            .ui = ui_ptr.cast();
        }
        may_trigger_vim_suspend_resume(false);
    }
}

fn legacy_attach(id: u64, width: i64, height: i64, rgb: bool, e: &mut ApiError) {
    let mut pair = Pair {
        key: api_string(c"rgb"),
        value: boolean_object(rgb),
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

fn focus(id: u64, gained: bool, e: &mut ApiError) {
    if lookup(id, Some(e)).is_none() {
        return;
    }
    // SAFETY: `current_ui` and FocusGained/FocusLost autocmds run on the main thread.
    unsafe {
        if gained {
            *crate::startup::globals_retired::current_ui
                .get()
                .cast::<u64>() = id;
            may_trigger_vim_suspend_resume(false);
        }
        do_autocmd_focusgained(gained);
    }
}

fn detach(id: u64, e: &mut ApiError) {
    disconnect(id, Some(e), false)
}

pub(crate) fn connect(id: u64, address: *mut u8, e: &mut ApiError) {
    // SAFETY: `address` is a NUL-terminated C string from the RPC/API boundary.
    let addr_cstr = unsafe { CStr::from_ptr(address.cast()) };
    with_ui_mut(id, Some(e), |ui, _| {
        let mut args = [object_string(api_string(addr_cstr))];
        push(ui, c"connect", borrowed_array(&mut args));
    });
}

fn stop(_ui: *mut RemoteUi) {}

fn resize(id: u64, width: i64, height: i64, e: &mut ApiError) {
    let resized = with_ui_mut(id, Some(e), |ui, e| {
        if width <= 0 || height <= 0 {
            if let Some(e) = e {
                helpers::set_error(e, 1, b"Expected width > 0 and height > 0");
            }
            return false;
        }
        ui.width = width as i32;
        ui.height = height as i32;
        true
    });
    if resized == Some(true) {
        crate::ui::reovim_ui_refresh();
    }
}

fn option(id: u64, name: String, value: Object, e: &mut ApiError) {
    let needs_refresh = with_ui_mut(id, Some(e), |ui, e| {
        e.is_some_and(|e| set_option(ui, false, name, value, e))
    });
    if needs_refresh == Some(true) {
        crate::ui::reovim_ui_refresh();
    }
}

fn resize_grid(id: u64, grid: i64, width: i64, height: i64, e: &mut ApiError) {
    if lookup(id, Some(e)).is_none() {
        return;
    }
    if grid == 1 {
        resize(id, width, height, e);
    } else {
        // SAFETY: `reovim_ui_grid_resize` runs on the main thread.
        unsafe { crate::ui::reovim_ui_grid_resize(grid as i32, width as i32, height as i32, e) };
    }
}

fn popup_height(id: u64, height: i64, e: &mut ApiError) {
    with_ui_mut(id, Some(e), |ui, e| {
        if height <= 0 {
            if let Some(e) = e {
                helpers::set_error(e, 1, b"Expected pum height > 0");
            }
            return;
        }
        if !ui.extensions[1] {
            if let Some(e) = e {
                helpers::set_error(e, 1, b"UI must support the ext_popupmenu option");
            }
            return;
        }
        ui.popup_lines = height as i32;
    });
}

fn popup_bounds(id: u64, width: f64, height: f64, row: f64, col: f64, e: &mut ApiError) {
    with_ui_mut(id, Some(e), |ui, e| {
        if !ui.extensions[1] {
            if let Some(e) = e {
                helpers::set_error(e, 1, b"UI must support the ext_popupmenu option");
            }
            return;
        }
        if width <= 0.0 {
            if let Some(e) = e {
                helpers::set_error(e, 1, b"Expected width > 0");
            }
            return;
        } else if height <= 0.0 {
            if let Some(e) = e {
                helpers::set_error(e, 1, b"Expected height > 0");
            }
            return;
        }
        ui.popup_row = row;
        ui.popup_col = col;
        ui.popup_width = width;
        ui.popup_height = height;
        ui.popup_position = true;
    });
}

fn broadcast(_id: u64, content: String, _e: &mut ApiError) {
    let mut any = false;
    for ui_ptr in (0..).map_while(crate::ui::attached_ui_at) {
        // SAFETY: `attached_ui_at` returns live attached `RemoteUi` pointers on the main thread.
        unsafe { ui_send(&mut *ui_ptr.cast::<RemoteUi>(), content) };
        any = true;
    }
    if any {
        crate::ui::reovim_ui_log_cstr(c"ui_send");
    }
}

// Retired `api/ui.c` entry points: exact C names and ABI, calling the Rust kernels directly
// with the Rust-owned Host table.
type ApiError = crate::decoration::ApiError;
macro_rules! entry {
    ($symbol:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the retired C entry point's argument, ownership and lifetime contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty),*) -> $ret {
            $body
        }
    };
    ($symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the retired C entry point's argument, ownership and lifetime contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: C API caller satisfies Neovim's `api/ui.c` entry-point contract.
            unsafe { $body }
        }
    };
}
entry!(remote_ui_disconnect,(id:u64,e:*mut ApiError,error_exit:bool)->(),disconnect(id,e.as_mut(),error_exit));
// C defines this only under EXITFREE;the unconditional export is unreferenced otherwise.
entry!(remote_ui_free_all_mem,safe,()->(),free_all());
entry!(remote_ui_wait_for_attach,safe,()->(),wait());
entry!(nvim_ui_attach,(id:u64,width:i64,height:i64,options:Dict,e:*mut ApiError)->(),attach(id,width,height,options,&mut *e));
entry!(ui_attach,(id:u64,width:i64,height:i64,rgb:bool,e:*mut ApiError)->(),legacy_attach(id,width,height,rgb,&mut *e));
entry!(nvim_ui_set_focus,(id:u64,gained:bool,e:*mut ApiError)->(),focus(id,gained,&mut *e));
entry!(nvim_ui_detach,(id:u64,e:*mut ApiError)->(),detach(id,&mut *e));
entry!(remote_ui_connect,(id:u64,address:*mut u8,e:*mut ApiError)->(),connect(id,address,&mut *e));
entry!(remote_ui_stop,safe,(ui:*mut RemoteUi)->(),stop(ui));
entry!(nvim_ui_try_resize,(id:u64,width:i64,height:i64,e:*mut ApiError)->(),resize(id,width,height,&mut *e));
entry!(nvim_ui_set_option,(id:u64,name:String,value:Object,e:*mut ApiError)->(),option(id,name,value,&mut *e));
entry!(nvim_ui_try_resize_grid,(id:u64,grid:i64,width:i64,height:i64,e:*mut ApiError)->(),resize_grid(id,grid,width,height,&mut *e));
entry!(nvim_ui_pum_set_height,(id:u64,height:i64,e:*mut ApiError)->(),popup_height(id,height,&mut *e));
entry!(nvim_ui_pum_set_bounds,(id:u64,width:f64,height:f64,row:f64,col:f64,e:*mut ApiError)->(),popup_bounds(id,width,height,row,col,&mut *e));
entry!(remote_ui_grid_clear,(ui:*mut RemoteUi,grid:i64)->(),grid_clear(&mut *ui,grid));
entry!(remote_ui_grid_resize,(ui:*mut RemoteUi,grid:i64,width:i64,height:i64)->(),grid_resize(&mut *ui,grid,width,height));
entry!(remote_ui_grid_scroll,(ui:*mut RemoteUi,grid:i64,top:i64,bottom:i64,left:i64,right:i64,rows:i64,cols:i64)->(),grid_scroll(&mut *ui,grid,top,bottom,left,right,rows,cols));
entry!(remote_ui_default_colors_set,(ui:*mut RemoteUi,fg:i64,bg:i64,sp:i64,cterm_fg:i64,cterm_bg:i64)->(),colors(&mut *ui,fg,bg,sp,cterm_fg,cterm_bg));
entry!(remote_ui_hl_attr_define,(ui:*mut RemoteUi,id:i64,rgb:HlAttrs,cterm:HlAttrs,info:Array)->(),attr_define(&mut *ui,id,rgb,cterm,info));
entry!(remote_ui_highlight_set,(ui:*mut RemoteUi,id:i32)->(),highlight_set(&mut *ui,id));
entry!(remote_ui_grid_cursor_goto,(ui:*mut RemoteUi,grid:i64,row:i64,col:i64)->(),grid_cursor(&mut *ui,grid,row,col));
entry!(remote_ui_cursor_goto,(ui:*mut RemoteUi,row:i64,col:i64)->(),cursor(&mut *ui,row,col));
entry!(remote_ui_put,(ui:*mut RemoteUi,cell:*const u8)->(),put_cell_bytes(&mut *ui, CStr::from_ptr(cell.cast()).to_bytes()));
entry!(remote_ui_raw_line,(ui:*mut RemoteUi,grid:i64,row:i64,start:i64,end:i64,clear:i64,clear_attr:i64,flags:i32,chunk:*const u32,attrs:*const i32)->(),{
    let ncells = (end - start).max(0) as usize;
    let (chunk_slice, attrs_slice) = if ncells == 0 {
        (&[][..], &[][..])
    } else {
        (slice::from_raw_parts(chunk, ncells), slice::from_raw_parts(attrs, ncells))
    };
    raw_line(&mut *ui,grid,row,start,end,clear,clear_attr,flags,chunk_slice,attrs_slice);
});
entry!(remote_ui_flush,(ui:*mut RemoteUi)->(),flush(&mut *ui));
entry!(remote_ui_ui_send,(ui:*mut RemoteUi,content:String)->(),ui_send(&mut *ui,content));
entry!(remote_ui_flush_pending_data,(ui:*mut RemoteUi)->(),pending(&mut *ui));
entry!(remote_ui_event,(ui:*mut RemoteUi,name:*mut u8,args:Array)->(),event(&mut *ui,name,args));
entry!(nvim_ui_send,(id:u64,content:String,e:*mut ApiError)->(),broadcast(id,content,&mut *e));

// Retired `ui_events_remote.generated.h` (gen_api_ui_events.lua over api/ui_events.in.h):
// one `push_call` per non-`remote_impl`/non-`client_impl` event, args in declaration order.
fn push_event(ui: &mut RemoteUi, name: &'static CStr, args: &mut [Object]) {
    // `noargs` is the immutable `ARRAY_DICT_INIT` global.
    let args = if args.is_empty() {
        helpers::empty_array()
    } else {
        borrowed_array(args)
    };
    push(ui, name, args)
}
macro_rules! event {
    ($symbol:ident,$name:literal,($($arg:ident:$ty:ty=>$obj:expr),*)) => {
        /// # Safety
        /// Retains the generated C remote UI event contract;`ui` is an attached Native RemoteUI.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $symbol(ui:*mut RemoteUi$(,$arg:$ty)*) {
            // SAFETY: Caller supplies a live attached `RemoteUi` pointer on the main thread.
            unsafe { push_event(&mut *ui, $name, &mut [$($obj),*]) }
        }
    };
}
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
    fn mpack_writer_at_and_write_grid_cell_variants() {
        let mut buf = [0u8; 64];
        buf[0] = 0x99;
        let mut w = MpackWriter::at(&mut buf, 1);
        let len_slot = w.write_dynamic_array16();
        let cell_a = grid::schar_from_slice(b"a");
        let cell_utf8 = grid::schar_from_slice("é".as_bytes());
        w.write_grid_cell(cell_a, 5, 1, -1); // [text, attr]
        w.write_grid_cell(cell_utf8, 5, 1, 5); // [text] (same attr, repeat=1)
        w.write_grid_cell(SPACE_SCHAR, 0, 3, 5); // [text, attr, repeat]
        w.patch_u16_be_at(len_slot, 3);
        let written = w.written();
        assert_eq!(
            &buf[..written],
            &[
                0x99, // preserved prefix
                0xdc, 0x00, 0x03, // array16(3)
                0x92, 0xa1, b'a', 0x05, // ["a", 5]
                0x91, 0xa2, 0xc3, 0xa9, // ["é"]
                0x93, 0xa1, b' ', 0x00, 0x03, // [" ", 0, 3]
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
    fn current_event_name_set_match_and_clear() {
        let mut name = CurrentEventName::EMPTY;
        assert_eq!(name.as_slice(), None);
        assert!(!name.matches(b"grid_line"));

        name.set(b"grid_line");
        assert_eq!(name.as_slice(), Some(&b"grid_line"[..]));
        assert!(name.matches(b"grid_line"));
        assert!(!name.matches(b"flush"));

        let max_name = [b'x'; 31];
        name.set(&max_name);
        assert_eq!(name.as_slice(), Some(&max_name[..]));

        name.clear();
        assert_eq!(name.as_slice(), None);
        assert!(!name.matches(b"grid_line"));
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
    }

    #[test]
    fn apply_ui_option_validates_types_extensions_and_effects() {
        let mut ui = RemoteUi::new(7, 80, 24);
        assert_eq!(
            apply_ui_option(
                &mut ui,
                true,
                b"override",
                UiOptionValue::Boolean(true),
                || NO_SCREEN,
                |_| {},
            ),
            UiOptionOutcome::ok(UiOptionEffect::None)
        );
        assert!(ui.override_capabilities);

        assert_eq!(
            apply_ui_option(
                &mut ui,
                false,
                b"rgb",
                UiOptionValue::Boolean(false),
                || NO_SCREEN,
                |_| {},
            ),
            UiOptionOutcome::ok(UiOptionEffect::Refresh)
        );
        assert!(!ui.rgb);

        assert_eq!(
            apply_ui_option(
                &mut ui,
                false,
                b"popupmenu_external",
                UiOptionValue::Boolean(true),
                || NO_SCREEN,
                |_| {},
            ),
            UiOptionOutcome::ok(UiOptionEffect::Refresh)
        );
        assert!(ui.extensions[1]);

        assert_eq!(
            apply_ui_option(
                &mut ui,
                false,
                b"ext_termcolors",
                UiOptionValue::Boolean(true),
                || NO_SCREEN,
                |_| {},
            ),
            UiOptionOutcome::ok(UiOptionEffect::EmitExtOption {
                option_name: Some(c"ext_termcolors"),
                enabled: true,
                reset_default_colors: true,
            })
        );
        assert!(ui.extensions[UI_EXT_TERMCOLORS]);

        assert_eq!(
            apply_ui_option(
                &mut ui,
                false,
                b"_debug_float",
                UiOptionValue::Boolean(false),
                || NO_SCREEN,
                |_| {},
            ),
            UiOptionOutcome::ok(UiOptionEffect::EmitExtOption {
                option_name: None,
                enabled: false,
                reset_default_colors: false,
            })
        );
        assert!(!ui.extensions[9]);

        assert_eq!(
            apply_ui_option(
                &mut ui,
                false,
                b"ext_linegrid",
                UiOptionValue::Boolean(true),
                || NO_SCREEN,
                |_| {},
            ),
            UiOptionOutcome {
                effect: UiOptionEffect::EmitExtOption {
                    option_name: Some(c"ext_linegrid"),
                    enabled: true,
                    reset_default_colors: false,
                },
                term_name: None,
                error: Some(UiOptionError::Message {
                    kind: 1,
                    msg: b"ext_linegrid option cannot be changed",
                }),
            }
        );
        assert!(ui.extensions[UI_EXT_LINEGRID]);

        assert_eq!(
            apply_ui_option(
                &mut ui,
                true,
                b"rgb",
                UiOptionValue::Integer(1),
                || NO_SCREEN,
                |_| {},
            ),
            UiOptionOutcome::err(UiOptionError::ExpectKind {
                want: helpers::ApiObjectKind::Boolean,
                actual_kind: 2,
            })
        );

        assert_eq!(
            apply_ui_option(
                &mut ui,
                true,
                b"stdin_fd",
                UiOptionValue::Integer(-1),
                || NO_SCREEN,
                |_| {},
            ),
            UiOptionOutcome::err(UiOptionError::InvalidNum {
                key: c"stdin_fd",
                value: -1,
            })
        );

        assert_eq!(
            apply_ui_option(
                &mut ui,
                true,
                b"no_such_option",
                UiOptionValue::Boolean(true),
                || NO_SCREEN,
                |_| {},
            ),
            UiOptionOutcome::err(UiOptionError::UnknownOption)
        );
    }

    #[test]
    fn translated_scratch_allocates_pair_and_array_buffers() {
        let mut scratch = TranslatedScratch::default();
        let empty = scratch.alloc_array(Vec::new());
        assert_eq!(empty.size, 0);
        assert!(empty.items.is_null());

        let pair = scratch.alloc_pair_array(
            object_dict(helpers::empty_dict()),
            object_string(api_string(c"echo")),
        );
        let built = scratch.alloc_array(vec![object_array(pair)]);
        assert_eq!(built.size, 1);
        assert!(!built.items.is_null());
        assert_eq!(scratch.arrays.len(), 1);
        assert_eq!(scratch.pairs.len(), 1);
        assert!(scratch.dicts.is_empty());
    }

    #[test]
    fn classify_incoming_event_routes_cmdline_and_wildmenu() {
        assert_eq!(
            classify_incoming_event(b"cmdline_show", false, false, false),
            IncomingEventAction::CmdlineFirstArg
        );
        assert_eq!(
            classify_incoming_event(b"cmdline_block_append", false, false, false),
            IncomingEventAction::CmdlineFirstArg
        );
        assert_eq!(
            classify_incoming_event(b"cmdline_block_show", false, false, false),
            IncomingEventAction::CmdlineBlockShow
        );
        assert_eq!(
            classify_incoming_event(b"cmdline_show", true, false, false),
            IncomingEventAction::PassthroughIncoming
        );
        assert_eq!(
            classify_incoming_event(b"popupmenu_show", true, true, false),
            IncomingEventAction::PopupmenuShow
        );
        assert_eq!(
            classify_incoming_event(b"popupmenu_select", true, true, true),
            IncomingEventAction::PassthroughStatic(c"wildmenu_select")
        );
        assert_eq!(
            classify_incoming_event(b"popupmenu_select", true, true, false),
            IncomingEventAction::PassthroughIncoming
        );
        assert_eq!(
            classify_incoming_event(b"popupmenu_hide", true, true, true),
            IncomingEventAction::PassthroughStatic(c"wildmenu_hide")
        );
        assert_eq!(
            classify_incoming_event(b"grid_line", true, true, true),
            IncomingEventAction::PassthroughIncoming
        );
    }
}
