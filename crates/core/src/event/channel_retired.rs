//! Retired `channel.c` (`REOVIM_RUST_CORE`): exports `reovim_channel_host` and all 23 non-static
//! C entry points (`channel_free_all_mem` under `feature = "exitfree"`), owning the file-scope
//! statics (`did_stdio`, `next_chan_id`) and static host callbacks previously in `channel.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    Host, TerminalOptions, reovim_channel_callback_reader_free,
    reovim_channel_callback_reader_start, reovim_channel_channel_all_info,
    reovim_channel_channel_alloc, reovim_channel_channel_close, reovim_channel_channel_connect,
    reovim_channel_channel_create_event, reovim_channel_channel_decref,
    reovim_channel_channel_from_connection, reovim_channel_channel_from_stdio,
    reovim_channel_channel_incref, reovim_channel_channel_info,
    reovim_channel_channel_info_changed, reovim_channel_channel_init,
    reovim_channel_channel_job_running, reovim_channel_channel_job_start,
    reovim_channel_channel_reader_callbacks, reovim_channel_channel_send,
    reovim_channel_channel_teardown, reovim_channel_channel_terminal_alloc,
    reovim_channel_on_channel_data, reovim_channel_on_job_stderr,
};
use crate::{
    allocation::{AllocationHost, Arena},
    decoration::{ApiArray as Array, ApiDict},
    event::{libuv_proc, rpc_channel as rpc},
    garray::ArrayHost,
    maps::Map,
    value::{
        Callback, Dict, Value, ValueHost,
        expression::{
            ExpressionHost,
            evaluator::{CallbackReader as Reader, EvaluatorHost},
        },
    },
};
use core::{
    ffi::{c_char, c_void},
    ptr,
};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    static reovim_array_host: ArrayHost;
    static reovim_value_host: ValueHost;
    static reovim_expression_host: ExpressionHost;
    static reovim_evaluator_host: EvaluatorHost;
    static reovim_rpc_channel_host: rpc::Host;
    static mut channels: Map;
    static mut on_print: Callback;
    static mut main_loop: u8;
    static exiting: bool;
    static headless_mode: bool;
    static embedded_mode: bool;
    static ui_client_channel_id: u64;
    static mut curbuf: *mut c_void;
    static e_invchan: u8;
    static e_invstream: u8;
    static e_invstreamrpc: u8;
    static e_invarg2: u8;
    static e_jobspawn: u8;
    static e_streamkey: u8;
    #[cfg(target_os = "macos")]
    static mut __stderrp: *mut c_void;
    #[cfg(target_os = "linux")]
    static mut stderr: *mut c_void;

    fn freopen(path: *const c_char, mode: *const c_char, stream: *mut c_void) -> *mut c_void;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn dup2(oldfd: i32, newfd: i32) -> i32;
    fn os_write(fd: i32, buf: *const u8, size: usize, nonblock: bool) -> isize;
    fn uv_strerror(err: i32) -> *const u8;
    fn pty_proc_close_master(ptyproc: *mut c_void);
    fn pty_proc_tty_name(ptyproc: *mut c_void) -> *const u8;
    fn pty_proc_resize(ptyproc: *mut c_void, width: u16, height: u16);
    fn pty_proc_resume(ptyproc: *mut c_void);
    fn terminal_close(term: *mut *mut c_void, status: i32);
    fn terminal_destroy(term: *mut *mut c_void);
    fn terminal_alloc(buf: *mut c_void, opts: TerminalOptions) -> *mut c_void;
    fn terminal_buf(term: *mut c_void) -> i32;
    fn api_free_luaref(luaref: i32);
    fn encode_tv2json(tv: *mut Value, opts: *mut c_void) -> *mut u8;
    fn apply_autocmds(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool;
    fn ui_client_attach_to_restarted_server();
    fn semsg(fmt: *const u8, ...) -> bool;
    fn logmsg(
        level: i32,
        context: *const u8,
        func: *const u8,
        line: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
}

const LOGLVL_ERR: i32 = 4;
const LOOP_EVENTS_OFFSET: usize = 1072;
#[cfg(target_os = "macos")]
const F_DUPFD_CLOEXEC: i32 = 67;
#[cfg(target_os = "linux")]
const F_DUPFD_CLOEXEC: i32 = 1030;

// File-scope statics previously defined in `channel.c`.
static mut DID_STDIO: bool = false;
/// Next free id for a job or rpc channel (`CHAN_STDERR + 1` == 3).
static mut NEXT_CHAN_ID: u64 = 3;

// Static callbacks previously defined in `channel.c`.

unsafe extern "C" fn reovim_channel_translate(s: *const u8) -> *const u8 {
    s
}

unsafe extern "C" fn reovim_channel_stderr_redirect() {
    #[cfg(target_os = "macos")]
    unsafe {
        let _ = freopen(c"/dev/null".as_ptr(), c"w".as_ptr(), __stderrp);
    }
    #[cfg(target_os = "linux")]
    unsafe {
        let _ = freopen(c"/dev/null".as_ptr(), c"w".as_ptr(), stderr);
    }
}

unsafe extern "C" fn reovim_channel_fd_duplicate(fd: i32) -> i32 {
    unsafe { fcntl(fd, F_DUPFD_CLOEXEC, 3i32) }
}

unsafe extern "C" fn reovim_channel_fd_redirect(from: i32, to: i32) -> i32 {
    unsafe { dup2(from, to) }
}

unsafe extern "C" fn reovim_channel_console(_op: i32, _arg: isize) -> isize {
    0
}

unsafe extern "C" fn reovim_channel_pty_init(
    out: *mut c_void,
    loop_: *mut c_void,
    data: *mut c_void,
) {
    #[cfg(unix)]
    unsafe {
        crate::os_pty::reovim_pty_proc_init(out, loop_, data);
    }
    #[cfg(windows)]
    unsafe {
        unsafe extern "C" {
            fn reovim_pty_proc_init(out: *mut c_void, loop_: *mut c_void, data: *mut c_void);
        }
        reovim_pty_proc_init(out, loop_, data);
    }
}

unsafe extern "C" fn reovim_channel_error(kind: i32, name: *const u8, number: u64) {
    unsafe {
        match kind {
            0 => {
                semsg(
                    &raw const e_invarg2,
                    c"terminal/pty job cannot be detached".as_ptr(),
                );
            }
            1 => {
                semsg(&raw const e_jobspawn, uv_strerror(number as i32), name);
            }
            2 => {
                semsg(&raw const e_streamkey, name, number);
            }
            _ => std::process::abort(),
        }
    }
}

unsafe extern "C" fn reovim_channel_log(kind: i32, error: i32) {
    if kind == 0 {
        unsafe {
            logmsg(
                LOGLVL_ERR,
                ptr::null(),
                c"reovim_channel_log".as_ptr().cast(),
                123,
                true,
                c"Failed to accept connection: %s".as_ptr().cast(),
                uv_strerror(error),
            );
        }
    }
}

// `NVIM_LOG_DEBUG` is off in this build.
unsafe extern "C" fn reovim_channel_debug_source() -> *const u8 {
    ptr::null()
}

unsafe extern "C" fn reovim_channel_log_created(_id: u64, _source: *const u8, _info: *const u8) {}

unsafe extern "C" fn reovim_channel_json(tv: *mut Value) -> *mut u8 {
    unsafe { encode_tv2json(tv, ptr::null_mut()) }
}

unsafe extern "C" fn reovim_channel_autocmd(
    event: i32,
    pattern: *const u8,
    fname: *const u8,
    force: bool,
    buf: *mut c_void,
) -> bool {
    unsafe { apply_autocmds(event, pattern.cast_mut(), fname.cast_mut(), force, buf) }
}

// SAFETY: the host table is immutable and its pointers name process-lifetime objects.
unsafe impl Sync for Host {}

#[unsafe(export_name = "reovim_channel_host")]
pub static reovim_channel_host: Host = Host {
    allocation: &raw const reovim_allocation_host,
    array: &raw const reovim_array_host,
    values: &raw const reovim_value_host,
    expression: &raw const reovim_expression_host,
    evaluator: &raw const reovim_evaluator_host,
    rpc: &raw const reovim_rpc_channel_host,
    rstream: &raw const libuv_proc::retired::reovim_rstream_host,
    wstream: &raw const libuv_proc::retired::reovim_wstream_host,
    proc: &raw const libuv_proc::retired::reovim_proc_host,
    libuv: &raw const libuv_proc::retired::reovim_libuv_proc_host,
    socket: &raw const libuv_proc::retired::reovim_socket_host,
    server: &raw const libuv_proc::retired::reovim_server_host,
    channels: &raw mut channels,
    next_id: &raw mut NEXT_CHAN_ID,
    did_stdio: &raw mut DID_STDIO,
    print_callback: &raw mut on_print,
    loop_: (&raw mut main_loop).cast(),
    events: (&raw mut main_loop)
        .wrapping_byte_add(LOOP_EVENTS_OFFSET)
        .cast(),
    exiting: &raw const exiting,
    headless: &raw const headless_mode,
    embedded: &raw const embedded_mode,
    ui_channel: &raw const ui_client_channel_id,
    curbuf: &raw mut curbuf,
    channel_size: 2008,
    id: 0,
    refs: 8,
    events_offset: 16,
    kind: 24,
    process: 32,
    socket_offset: 32,
    stdio_in: 32,
    stdio_out: 496,
    err_closed: 32,
    internal_cb: 32,
    internal_closed: 36,
    is_rpc: 1752,
    detach: 1753,
    rpc_offset: 1760,
    term: 1848,
    data_reader: 1856,
    err_reader: 1920,
    exit_callback: 1984,
    exit_status: 2000,
    busy: 2004,
    scheduled: 2005,
    process_exepath: 64,
    process_state_cb: 1416,
    process_cwd: 48,
    process_env: 72,
    process_overlapped: 1442,
    process_noinherit: 1444,
    pty_width: 1488,
    pty_height: 1490,
    buffer_channel: 10176,
    watcher_address: 0,
    errors: [
        &raw const e_invchan,
        &raw const e_invstream,
        &raw const e_invstreamrpc,
        c"Can't send data to closed stream".as_ptr().cast(),
        c"Can't send raw data to rpc channel".as_ptr().cast(),
    ],
    no_ref: -2,
    list_len: -3,
    chan_open: 24,
    chan_info: 23,
    windows: cfg!(windows),
    debug: false,
    translate: reovim_channel_translate,
    redirect_stderr: reovim_channel_stderr_redirect,
    fd_write: os_write,
    fd_duplicate: reovim_channel_fd_duplicate,
    fd_redirect: reovim_channel_fd_redirect,
    console: reovim_channel_console,
    pty_init: reovim_channel_pty_init,
    pty_close_master: pty_proc_close_master,
    pty_name: pty_proc_tty_name,
    pty_resize: pty_proc_resize,
    pty_resume: pty_proc_resume,
    terminal_close,
    terminal_destroy,
    terminal_alloc,
    terminal_buf,
    free_luaref: api_free_luaref,
    error: reovim_channel_error,
    log: reovim_channel_log,
    debug_source: reovim_channel_debug_source,
    log_created: reovim_channel_log_created,
    json: reovim_channel_json,
    autocmd: reovim_channel_autocmd,
    restart: ui_client_attach_to_restarted_server,
};

fn host() -> *const Host {
    &raw const reovim_channel_host
}

// All 23 non-static C entry points of the retired `channel.c`.

#[unsafe(export_name = "channel_teardown")]
pub unsafe extern "C" fn channel_teardown() {
    unsafe { reovim_channel_channel_teardown(host()) }
}

#[cfg(feature = "exitfree")]
#[unsafe(export_name = "channel_free_all_mem")]
pub unsafe extern "C" fn channel_free_all_mem() {
    unsafe { super::reovim_channel_channel_free_all_mem(host()) }
}

#[unsafe(export_name = "channel_close")]
pub unsafe extern "C" fn channel_close(id: u64, part: i32, error: *mut *const u8) -> bool {
    unsafe { reovim_channel_channel_close(id, part, error, host()) }
}

#[unsafe(export_name = "channel_init")]
pub unsafe extern "C" fn channel_init() {
    unsafe { reovim_channel_channel_init(host()) }
}

#[unsafe(export_name = "channel_alloc")]
pub unsafe extern "C" fn channel_alloc(kind: i32) -> *mut c_void {
    unsafe { reovim_channel_channel_alloc(kind, host()) }
}

#[unsafe(export_name = "channel_create_event")]
pub unsafe extern "C" fn channel_create_event(chan: *mut c_void, ext_source: *const u8) {
    unsafe { reovim_channel_channel_create_event(chan, ext_source, host()) }
}

#[unsafe(export_name = "channel_incref")]
pub unsafe extern "C" fn channel_incref(chan: *mut c_void) {
    unsafe { reovim_channel_channel_incref(chan, host()) }
}

#[unsafe(export_name = "channel_decref")]
pub unsafe extern "C" fn channel_decref(chan: *mut c_void) {
    unsafe { reovim_channel_channel_decref(chan, host()) }
}

#[unsafe(export_name = "callback_reader_free")]
pub unsafe extern "C" fn callback_reader_free(reader: *mut Reader) {
    unsafe { reovim_channel_callback_reader_free(reader, host()) }
}

#[unsafe(export_name = "callback_reader_start")]
pub unsafe extern "C" fn callback_reader_start(reader: *mut Reader, kind: *const u8) {
    unsafe { reovim_channel_callback_reader_start(reader, kind, host()) }
}

#[allow(clippy::too_many_arguments)]
#[unsafe(export_name = "channel_job_start")]
pub unsafe extern "C" fn channel_job_start(
    argv: *mut *mut u8,
    exepath: *const u8,
    on_stdout: Reader,
    on_stderr: Reader,
    on_exit: Callback,
    pty: bool,
    rpc: bool,
    overlapped: bool,
    detach: bool,
    stdin_mode: i32,
    cwd: *const u8,
    pty_width: u16,
    pty_height: u16,
    env: *mut Dict,
    status_out: *mut i64,
) -> *mut c_void {
    unsafe {
        reovim_channel_channel_job_start(
            argv,
            exepath,
            &raw const on_stdout,
            &raw const on_stderr,
            on_exit,
            pty,
            rpc,
            overlapped,
            detach,
            stdin_mode,
            cwd,
            pty_width,
            pty_height,
            env,
            status_out,
            host(),
        )
    }
}

#[unsafe(export_name = "channel_connect")]
pub unsafe extern "C" fn channel_connect(
    tcp: bool,
    address: *const u8,
    rpc: bool,
    on_output: Reader,
    timeout: i32,
    error: *mut *const u8,
) -> u64 {
    unsafe {
        // `sizeof(uv_connect_t) == 96` on macOS arm64 / Linux x86_64.
        let mut request = [0u64; 12];
        reovim_channel_channel_connect(
            tcp,
            address,
            rpc,
            &raw const on_output,
            timeout,
            error,
            request.as_mut_ptr().cast(),
            host(),
        )
    }
}

#[unsafe(export_name = "channel_from_connection")]
pub unsafe extern "C" fn channel_from_connection(watcher: *mut c_void) {
    unsafe { reovim_channel_channel_from_connection(watcher, host()) }
}

#[unsafe(export_name = "channel_from_stdio")]
pub unsafe extern "C" fn channel_from_stdio(
    rpc: bool,
    on_output: Reader,
    error: *mut *const u8,
) -> u64 {
    unsafe { reovim_channel_channel_from_stdio(rpc, &raw const on_output, error, host()) }
}

#[unsafe(export_name = "channel_send")]
pub unsafe extern "C" fn channel_send(
    id: u64,
    data: *mut u8,
    len: usize,
    data_owned: bool,
    error: *mut *const u8,
) -> usize {
    unsafe { reovim_channel_channel_send(id, data, len, data_owned, error, host()) }
}

#[unsafe(export_name = "on_channel_data")]
pub unsafe extern "C" fn on_channel_data(
    stream: *mut c_void,
    buf: *const u8,
    count: usize,
    data: *mut c_void,
    eof: bool,
) -> usize {
    unsafe { reovim_channel_on_channel_data(stream, buf, count, data, eof, host()) }
}

#[unsafe(export_name = "on_job_stderr")]
pub unsafe extern "C" fn on_job_stderr(
    stream: *mut c_void,
    buf: *const u8,
    count: usize,
    data: *mut c_void,
    eof: bool,
) -> usize {
    unsafe { reovim_channel_on_job_stderr(stream, buf, count, data, eof, host()) }
}

#[unsafe(export_name = "channel_reader_callbacks")]
pub unsafe extern "C" fn channel_reader_callbacks(chan: *mut c_void, reader: *mut Reader) {
    unsafe { reovim_channel_channel_reader_callbacks(chan, reader, host()) }
}

#[unsafe(export_name = "channel_terminal_alloc")]
pub unsafe extern "C" fn channel_terminal_alloc(buf: *mut c_void, chan: *mut c_void) {
    unsafe { reovim_channel_channel_terminal_alloc(buf, chan, host()) }
}

#[unsafe(export_name = "channel_info_changed")]
pub unsafe extern "C" fn channel_info_changed(chan: *mut c_void, new_chan: bool) {
    unsafe { reovim_channel_channel_info_changed(chan, new_chan, host()) }
}

#[unsafe(export_name = "channel_job_running")]
pub unsafe extern "C" fn channel_job_running(id: u64) -> bool {
    unsafe { reovim_channel_channel_job_running(id, host()) }
}

#[unsafe(export_name = "channel_info")]
pub unsafe extern "C" fn channel_info(id: u64, arena: *mut Arena) -> ApiDict {
    unsafe { reovim_channel_channel_info(id, arena, host()) }
}

#[unsafe(export_name = "channel_all_info")]
pub unsafe extern "C" fn channel_all_info(arena: *mut Arena) -> Array {
    unsafe { reovim_channel_channel_all_info(arena, host()) }
}
