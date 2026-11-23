//! Retired `os/input.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points, file-static state, `reovim_breakcheck_count`, and
//! `reovim_os_input_host` live here.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    MouseClicks, OsHost, reovim_cursorhold_event, reovim_fast_breakcheck, reovim_input_available,
    reovim_input_blocking, reovim_input_enqueue, reovim_input_enqueue_mouse,
    reovim_input_enqueue_raw, reovim_input_get, reovim_input_read_cb, reovim_input_start,
    reovim_input_stop, reovim_line_breakcheck, reovim_os_breakcheck, reovim_os_char_avail,
    reovim_os_input_ready, reovim_os_isatty, reovim_veryfast_breakcheck,
};
use crate::{
    decoration::ApiString,
    input::{
        buffer::BufferHost,
        state::{Event, StateHost},
    },
};
use core::{ffi::c_void, ptr};

const READ_BUFFER_SIZE: usize = 0xfff;
const MAX_KEY_CODE_LEN: usize = 6;
const INPUT_BUFFER_SIZE: usize = (READ_BUFFER_SIZE * 4) + MAX_KEY_CODE_LEN;

const BUF_MAPPED_CTRL_C_OFFSET: usize = 12496;

const EVENT_CURSORHOLD: i32 = 37;
const EVENT_CURSORHOLDI: i32 = 38;

const KE_LEFTMOUSE: i32 = 44;
const KE_MIDDLEMOUSE: i32 = 47;
const KE_RIGHTMOUSE: i32 = 50;
const KE_RIGHTRELEASE: i32 = 52;
const KE_MOUSEDOWN: i32 = 75;
const KE_MOUSERIGHT: i32 = 78;
const KE_X1MOUSE: i32 = 89;
const KE_X2MOUSE: i32 = 92;
const KE_X2RELEASE: i32 = 94;
const KE_MOUSEMOVE: i32 = 100;

const MOD_MASK_2CLICK: u8 = 32;
const MOD_MASK_3CLICK: u8 = 64;
const MOD_MASK_4CLICK: u8 = 96;

const FSK_KEYCODE: i32 = 1;

const K_SPECIAL: u8 = 128;
const KS_MODIFIER: u8 = 252;
const KS_EXTRA: u8 = 253;
const KS_SPECIAL: u8 = 254;
const KE_FILLER: u8 = 88;
const KE_EVENT: u8 = 102;

const UV_TTY: i32 = 14;

/// Storage matching `RStream` (`sizeof(RStream) == 464`, `alignof(RStream) == 8`,
/// `offsetof(RStream, s.closed) == 0`).
#[repr(C, align(8))]
struct ReadStreamStorage {
    closed: bool,
    rest: [u8; 463],
}

const _: () = assert!(core::mem::size_of::<ReadStreamStorage>() == 464);
const _: () = assert!(core::mem::align_of::<ReadStreamStorage>() == 8);
const _: () = assert!(core::mem::offset_of!(ReadStreamStorage, closed) == 0);

static mut READ_STREAM: ReadStreamStorage = ReadStreamStorage {
    closed: true,
    rest: [0; 463],
};
static mut INPUT_BUFFER: [u8; INPUT_BUFFER_SIZE] = [0; INPUT_BUFFER_SIZE];
static mut INPUT_READ_POS: *mut u8 = (&raw mut INPUT_BUFFER).cast();
static mut INPUT_WRITE_POS: *mut u8 = (&raw mut INPUT_BUFFER).cast();
static mut INPUT_EOF: bool = false;
static mut BLOCKING: bool = false;
static mut CURSORHOLD_TIME: i32 = 0;
static mut CURSORHOLD_TB_CHANGE_CNT: i32 = 0;
static mut MOUSE_CLICKS: MouseClicks = MouseClicks {
    count: 0,
    code: 0,
    grid: 0,
    column: 0,
    row: 0,
    time: 0,
};
static mut EVENT_INDEX: i32 = 0;

#[unsafe(no_mangle)]
pub static mut reovim_breakcheck_count: i32 = 0;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_input_buffer_host: BufferHost;
    static reovim_state_host: StateHost;
    static mut used_stdin: bool;
    static mut main_loop: c_void;
    static p_ut: i64;
    static mapped_ctrl_c: i32;
    static mut ctrl_c_interrupts: bool;
    static silent_mode: bool;
    static mut did_cursorhold: bool;
    static mut current_ui: u64;
    static p_mouset: i64;
    static Columns: i32;
    static Rows: i32;
    static do_profiling: i32;
    static ch_before_blocking_events: *mut c_void;
    static mut reovim_profile_input_wait_time: u64;
    static mut reovim_profile_wait_time: u64;

    fn getout(exitval: i32) -> !;
    fn uv_guess_handle(file: i32) -> i32;
    fn rstream_start(
        stream: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut c_void, bool) -> usize,
        data: *mut c_void,
    );
    fn multiqueue_put_event(queue: *mut c_void, event: Event);
}

unsafe extern "C" fn input_read_cb(
    stream: *mut c_void,
    buf: *const u8,
    c: usize,
    data: *mut c_void,
    at_eof: bool,
) -> usize {
    unsafe {
        reovim_input_read_cb(
            stream,
            buf,
            c,
            data,
            at_eof,
            &raw const reovim_os_input_host,
        )
    }
}

unsafe extern "C" fn cursorhold_event(argv: *mut *mut c_void) {
    unsafe { reovim_cursorhold_event(argv, &raw const reovim_os_input_host) }
}

unsafe extern "C" fn reovim_os_stream_start(stream: *mut c_void) {
    unsafe { rstream_start(stream, input_read_cb, ptr::null_mut()) }
}

unsafe extern "C" fn reovim_os_queue_hold() {
    unsafe {
        let events = *(*reovim_os_input_host.state).events;
        multiqueue_put_event(
            events,
            Event {
                handler: Some(cursorhold_event),
                arguments: [ptr::null_mut(); 10],
            },
        );
    }
}

unsafe extern "C" fn reovim_os_is_terminal(descriptor: i32) -> bool {
    unsafe { uv_guess_handle(descriptor) == UV_TTY }
}

unsafe extern "C" fn reovim_os_log_wait(_events: bool) {}

/// `_()` does not translate in this build (`ENABLE_LIBINTL=OFF`).
unsafe extern "C" fn reovim_os_translate(text: *const u8) -> *const u8 {
    text
}

// SAFETY: `OsHost` holds immutable addresses of process-lifetime C/Rust statics and function pointers.
unsafe impl Sync for OsHost {}

#[unsafe(no_mangle)]
pub static reovim_os_input_host: OsHost = OsHost {
    buffers: &raw const reovim_input_buffer_host,
    state: &raw const reovim_state_host,
    stream: (&raw mut READ_STREAM).cast(),
    stream_closed: (&raw const READ_STREAM).cast(),
    used_stdin: &raw mut used_stdin,
    loop_state: &raw mut main_loop,
    buffer: (&raw mut INPUT_BUFFER).cast(),
    capacity: INPUT_BUFFER_SIZE,
    read: &raw mut INPUT_READ_POS,
    write: &raw mut INPUT_WRITE_POS,
    eof: &raw mut INPUT_EOF,
    blocking: &raw mut BLOCKING,
    hold_time: &raw mut CURSORHOLD_TIME,
    hold_changed: &raw mut CURSORHOLD_TB_CHANGE_CNT,
    hold_option: &raw const p_ut,
    mapped_control_c: &raw const mapped_ctrl_c,
    buffer_mapped_offset: BUF_MAPPED_CTRL_C_OFFSET,
    interrupt_control_c: &raw mut ctrl_c_interrupts,
    silent: &raw const silent_mode,
    hold_triggered: &raw mut did_cursorhold,
    hold_events: [EVENT_CURSORHOLD, EVENT_CURSORHOLDI],
    stream_start: reovim_os_stream_start,
    queue_hold: reovim_os_queue_hold,
    breakcheck_count: &raw mut reovim_breakcheck_count,
    is_terminal: reovim_os_is_terminal,
    current_ui: &raw mut current_ui,
    mouse_state: &raw mut MOUSE_CLICKS,
    mouse_time: &raw const p_mouset,
    mouse_ranges: [
        [KE_LEFTMOUSE, KE_RIGHTRELEASE],
        [KE_X1MOUSE, KE_X2RELEASE],
        [KE_MOUSEDOWN, KE_MOUSERIGHT],
    ],
    mouse_move: KE_MOUSEMOVE,
    mouse_clicks: [
        KE_LEFTMOUSE,
        KE_RIGHTMOUSE,
        KE_MIDDLEMOUSE,
        KE_X1MOUSE,
        KE_X2MOUSE,
    ],
    click_modifiers: [MOD_MASK_2CLICK, MOD_MASK_3CLICK, MOD_MASK_4CLICK],
    input_flags: FSK_KEYCODE,
    key_bytes: [K_SPECIAL, KS_MODIFIER, KS_EXTRA, KS_SPECIAL, KE_FILLER],
    columns: &raw const Columns,
    rows: &raw const Rows,
    profiling: &raw const do_profiling,
    blocking_events: &raw const ch_before_blocking_events,
    log_wait: reovim_os_log_wait,
    event_index: &raw mut EVENT_INDEX,
    event_key: [K_SPECIAL, KS_EXTRA, KE_EVENT],
    quit: getout,
    translate: reovim_os_translate,
    profile_input_wait: &raw mut reovim_profile_input_wait_time,
    profile_total_wait: &raw mut reovim_profile_wait_time,
};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_start() {
    unsafe { reovim_input_start(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_stop() {
    unsafe { reovim_input_stop(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_get(
    buf: *mut u8,
    maxlen: i32,
    ms: i32,
    tb_change_cnt: i32,
    events: *mut c_void,
) -> i32 {
    unsafe {
        reovim_input_get(
            buf,
            maxlen,
            ms,
            tb_change_cnt,
            events,
            &raw const reovim_os_input_host,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_char_avail() -> bool {
    unsafe { reovim_os_char_avail(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_breakcheck() {
    unsafe { reovim_os_breakcheck(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn line_breakcheck() {
    unsafe { reovim_line_breakcheck(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_breakcheck() {
    unsafe { reovim_fast_breakcheck(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn veryfast_breakcheck() {
    unsafe { reovim_veryfast_breakcheck(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_isatty(fd: i32) -> bool {
    unsafe { reovim_os_isatty(fd, &raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_available() -> usize {
    unsafe { reovim_input_available(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_enqueue_raw(data: *const u8, size: usize) {
    unsafe { reovim_input_enqueue_raw(data, size, &raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_enqueue(chan_id: u64, keys: ApiString) -> usize {
    unsafe { reovim_input_enqueue(chan_id, keys, &raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_enqueue_mouse(
    code: i32,
    modifier: u8,
    grid: i32,
    row: i32,
    col: i32,
) {
    unsafe {
        reovim_input_enqueue_mouse(
            code,
            modifier,
            grid,
            row,
            col,
            &raw const reovim_os_input_host,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_blocking() -> bool {
    unsafe { reovim_input_blocking(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_input_ready(events: *mut c_void) -> bool {
    unsafe { reovim_os_input_ready(events, &raw const reovim_os_input_host) }
}
