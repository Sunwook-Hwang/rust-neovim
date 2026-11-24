//! Retired `os/input.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points, file-static state, `reovim_breakcheck_count`, and
//! `reovim_os_input_host` live here.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    MouseClicks, OsHost, reovim_cursorhold_event, reovim_fast_breakcheck, reovim_input_available,
    reovim_input_blocking, reovim_input_enqueue_raw, reovim_input_read_cb, reovim_input_start,
    reovim_line_breakcheck, reovim_os_breakcheck, reovim_os_char_avail, reovim_os_isatty,
};
use crate::foundations::state_retired::reovim_state_host;
use crate::input::buffer::retired::reovim_input_buffer_host;
use crate::input::state::Event;
use crate::profile_retired::reovim_profile_input_wait_time;
use crate::profile_retired::reovim_profile_wait_time;
use core::{ffi::c_void, ptr};

const READ_BUFFER_SIZE: usize = 0xfff;
const MAX_KEY_CODE_LEN: usize = 6;
const INPUT_BUFFER_SIZE: usize = (READ_BUFFER_SIZE * 4) + MAX_KEY_CODE_LEN;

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

const MOD_MASK_2CLICK: u8 = 32;
const MOD_MASK_3CLICK: u8 = 64;
const MOD_MASK_4CLICK: u8 = 96;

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
    pub(super) fn getout(exitval: i32) -> !;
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

pub(super) unsafe fn reovim_os_stream_start(stream: *mut c_void) {
    unsafe { rstream_start(stream, input_read_cb, ptr::null_mut()) }
}

pub(super) unsafe fn reovim_os_queue_hold() {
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

pub(super) unsafe fn reovim_os_is_terminal(descriptor: i32) -> bool {
    unsafe { uv_guess_handle(descriptor) == UV_TTY }
}

// SAFETY: `OsHost` holds immutable addresses of process-lifetime C/Rust statics.
unsafe impl Sync for OsHost {}

#[unsafe(no_mangle)]
pub static reovim_os_input_host: OsHost = OsHost {
    buffers: &raw const reovim_input_buffer_host,
    state: &raw const reovim_state_host,
    stream: (&raw mut READ_STREAM).cast(),
    stream_closed: (&raw const READ_STREAM).cast(),
    used_stdin: (&raw mut crate::startup::globals_retired::used_stdin).cast::<bool>(),
    loop_state: (&raw mut crate::startup::globals_retired::main_loop).cast::<c_void>(),
    buffer: (&raw mut INPUT_BUFFER).cast(),
    read: &raw mut INPUT_READ_POS,
    write: &raw mut INPUT_WRITE_POS,
    eof: &raw mut INPUT_EOF,
    blocking: &raw mut BLOCKING,
    hold_time: &raw mut CURSORHOLD_TIME,
    hold_changed: &raw mut CURSORHOLD_TB_CHANGE_CNT,
    hold_option: (&raw const crate::startup::globals_retired::p_ut).cast::<i64>(),
    mapped_control_c: (&raw const crate::startup::globals_retired::mapped_ctrl_c).cast::<i32>(),
    interrupt_control_c: (&raw mut crate::startup::globals_retired::ctrl_c_interrupts)
        .cast::<bool>(),
    silent: (&raw const crate::startup::globals_retired::silent_mode).cast::<bool>(),
    hold_triggered: (&raw mut crate::startup::globals_retired::did_cursorhold).cast::<bool>(),
    hold_events: [EVENT_CURSORHOLD, EVENT_CURSORHOLDI],
    breakcheck_count: &raw mut reovim_breakcheck_count,
    current_ui: (&raw mut crate::startup::globals_retired::current_ui).cast::<u64>(),
    mouse_state: &raw mut MOUSE_CLICKS,
    mouse_time: (&raw const crate::startup::globals_retired::p_mouset).cast::<i64>(),
    mouse_ranges: [
        [KE_LEFTMOUSE, KE_RIGHTRELEASE],
        [KE_X1MOUSE, KE_X2RELEASE],
        [KE_MOUSEDOWN, KE_MOUSERIGHT],
    ],
    mouse_clicks: [
        KE_LEFTMOUSE,
        KE_RIGHTMOUSE,
        KE_MIDDLEMOUSE,
        KE_X1MOUSE,
        KE_X2MOUSE,
    ],
    click_modifiers: [MOD_MASK_2CLICK, MOD_MASK_3CLICK, MOD_MASK_4CLICK],
    key_bytes: [K_SPECIAL, KS_MODIFIER, KS_EXTRA, KS_SPECIAL, KE_FILLER],
    columns: (&raw const crate::startup::globals_retired::Columns).cast::<i32>(),
    rows: (&raw const crate::startup::globals_retired::Rows).cast::<i32>(),
    profiling: (&raw const crate::startup::globals_retired::do_profiling).cast::<i32>(),
    blocking_events: (&raw const crate::startup::globals_retired::ch_before_blocking_events)
        .cast::<*mut c_void>(),
    event_index: &raw mut EVENT_INDEX,
    event_key: [K_SPECIAL, KS_EXTRA, KE_EVENT],
    profile_input_wait: &raw mut reovim_profile_input_wait_time,
    profile_total_wait: &raw mut reovim_profile_wait_time,
};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_start() {
    unsafe { reovim_input_start(&raw const reovim_os_input_host) }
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
pub unsafe extern "C" fn input_blocking() -> bool {
    unsafe { reovim_input_blocking(&raw const reovim_os_input_host) }
}
