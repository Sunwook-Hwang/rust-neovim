//! Retired C entry point, process exit hooks, and startup helpers from `neovim/src/nvim/main.c`.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc,
    clashing_extern_declarations
)]
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

#[cfg(all(feature = "nvim-main", not(test)))]
use super::entry;
use super::{diagnostics, early, globals_retired, params::StartupParams};
use crate::event::lifecycle::{
    leave::{reovim_getout, reovim_preserve_exit},
    reovim_event_init, reovim_event_teardown, reovim_os_exit,
};
use crate::value::abi_types::CallbackReader;
use core::ffi::{c_char, c_int, c_void};
#[cfg(all(feature = "nvim-main", not(test)))]
use core::mem::MaybeUninit;
use core::ptr;
use reovim_base::SyncCell;
use reovim_base::typed_refs::{BufferRef, TabpageRef, WindowRef, buf, tab, win};

// Verified C layout constants for macOS arm64 (neovim/src + build/reovim).
const LOOP_EVENTS_OFFSET: usize = 1072;
pub(super) const ALIST_ID_OFFSET: usize = 28;
pub(super) const AENTRY_SIZE: usize = 16;

pub(super) const TAB_TP_NEXT: usize = 8;
const TAB_TP_FIRSTWIN: usize = 40;

pub(super) const WIN_W_BUFFER: usize = 8;
pub(super) const WIN_W_NEXT: usize = 112;
const WIN_W_CURSOR_LNUM: usize = 136;
pub(super) const WIN_W_ARG_IDX: usize = 784;
const WIN_W_ARG_IDX_INVALID: usize = 788;
const WIN_W_P_DIFF: usize = 824;
pub(super) const WIN_W_P_FDL: usize = 872;
pub(super) const WIN_W_P_PVW: usize = 996;
const WIN_W_P_SCB: usize = 1096;
pub(super) const WIN_W_FLOATING: usize = 10417;

pub(super) const BUF_HANDLE: usize = 0;
const BUF_ML_LINE_COUNT: usize = 8;
pub(super) const BUF_ML_MFP: usize = 16;
pub(super) const BUF_B_NEXT: usize = 120;
pub(super) const BUF_B_FFNAME: usize = 160;
const BUF_B_FNAME: usize = 176;
const BUF_B_P_BIN: usize = 10136;
const BUF_B_P_RO: usize = 10616;

const MEMFILE_MF_FNAME: usize = 0;

pub(super) const VV_PROGNAME: c_int = 27;
const VV_SWAPCOMMAND: c_int = 49;
const VV_OLDFILES: c_int = 58;
pub(super) const VV_PROGPATH: c_int = 60;
const VV_VIM_DID_ENTER: c_int = 75;
pub(super) const VV_ARGF: c_int = 88;
const VV_EXITING: c_int = 91;
const VV_VIM_DID_INIT: c_int = 94;
pub(super) const VV_STARTTIME: c_int = 104;
const VV_EXITREASON: c_int = 105;

const VAR_NUMBER: c_int = 1;

const EVENT_BUFENTER: c_int = 3;
const EVENT_BUFUNLOAD: c_int = 15;
const EVENT_BUFWINLEAVE: c_int = 17;
const EVENT_VIMENTER: c_int = 132;
const EVENT_VIMLEAVE: c_int = 133;
const EVENT_VIMLEAVEPRE: c_int = 134;

pub(super) use crate::options::ids::{
    K_OPT_ARABIC, K_OPT_KEYMAP, K_OPT_RIGHTLEFT, K_OPT_SHADAFILE, K_OPT_VERBOSEFILE,
};
use crate::options::ids::{K_OPT_ERRORFILE, K_OPT_SHORTMESS, K_OPT_WINDOW};

const K_XDG_CONFIG_DIRS: c_int = 5;
const K_EQUAL_FILES: c_int = 1;
const SID_CARG: c_int = -3;
pub(super) const PATHSEP: u8 = b'/';
pub(super) const MAXPATHL: usize = 4096;
pub const IOSIZE: usize = 1025;
pub(super) const MAXLNUM: c_int = i32::MAX;
pub(super) const EDIT_QF: c_int = 4;
const UPD_VALID: c_int = 10;
const UPD_NOT_VALID: c_int = 40;
const K_NOP: c_int = -25085;
const K_OPT_CB_FLAG_UNNAMED: u32 = 1;
const K_OPT_CB_FLAG_UNNAMEDPLUS: u32 = 2;
pub(super) const LUA_GLOBALSINDEX: c_int = -10002;

const OPT_VAL_BOOLEAN: c_int = 0;
const OPT_VAL_NUMBER: c_int = 1;
const OPT_VAL_STRING: c_int = 2;

const ERR_ARG_MISSING: &core::ffi::CStr = c"Argument missing after";
const ERR_OPT_GARBAGE: &core::ffi::CStr = c"Garbage after option argument";
const ERR_OPT_UNKNOWN: &core::ffi::CStr = c"Unknown option argument";
const ERR_TOO_MANY_ARGS: &core::ffi::CStr = c"Too many edit arguments";
const ERR_EXTRA_CMD: &core::ffi::CStr =
    c"Too many \"+command\", \"-c command\" or \"--cmd command\" arguments";
const ERR_EMBED_CONFLICT: &core::ffi::CStr = c"--embed conflicts with -es/-Es/-l";
const ERR_CONFLICTING_CONFIGS: &core::ffi::CStr = c"E5422: Conflicting configs: \"%s\" \"%s\"";
const ERR_CANNOT_READ: &core::ffi::CStr = c"E282: Cannot read from \"%s\"";

static argv0_storage: SyncCell<*mut c_char> = SyncCell::new(ptr::null_mut());

#[inline]
pub(super) unsafe fn argv0() -> *const c_char {
    // SAFETY: `argv0_storage` is initialized once at process entry on the main thread.
    unsafe { *argv0_storage.get() }
}

type OptVal = crate::options::OptionValue;
use crate::options::{OptionData as OptValData, OptionString as NvimString};

const _: () = assert!(core::mem::size_of::<CallbackReader>() == 64);
const _: () = assert!(
    core::mem::offset_of!(CallbackReader, buffer)
        + core::mem::offset_of!(crate::garray::GArray, growsize)
        == 36
);

/// `CALLBACK_READER_INIT` (`channel_defs.h`); `GA_EMPTY_INIT_VALUE` is `{0, 0, 0, 1, NULL}`.
fn callback_reader_init() -> CallbackReader {
    CallbackReader {
        callback: crate::value::Callback {
            data: crate::value::CallbackPayload {
                pointer: ptr::null_mut(),
            },
            kind: 0,
        },
        dict: ptr::null_mut(),
        buffer: crate::garray::GArray {
            len: 0,
            maxlen: 0,
            itemsize: 0,
            growsize: 1,
            data: ptr::null_mut(),
        },
        eof: false,
        buffered: false,
        forward_error: false,
        kind: ptr::null(),
    }
}

#[inline]
pub(super) unsafe fn c_stdout() -> *mut c_void {
    // SAFETY: Reading C `stdout` global pointer is valid on the main thread.
    unsafe { stdout }
}

#[inline]
pub(super) unsafe fn c_stderr() -> *mut c_void {
    // SAFETY: Reading C `stderr` global pointer is valid on the main thread.
    unsafe { stderr }
}

pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_os_isatty as os_isatty;
pub(super) fn diffopt_horizontal() -> bool {
    // SAFETY: Reading `diffopt_horizontal` flag has no preconditions.
    unsafe { crate::upcalls_l2::reovim_upcall_l2_diffopt_horizontal() }
}

pub(super) unsafe fn time_init(fname: *const c_char, proc_name: *const c_char) {
    // SAFETY: Caller passes valid NUL-terminated C strings (or NULL) for `time_init`.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_time_init(fname.cast(), proc_name.cast()) }
}

pub(super) unsafe fn time_start(mesg: *const c_char) {
    // SAFETY: Caller passes a valid NUL-terminated C string for `time_start`.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_time_start(mesg.cast()) }
}

pub(super) unsafe fn path_tail(fname: *const c_char) -> *mut c_char {
    // SAFETY: Caller passes a valid NUL-terminated path C string.
    unsafe { crate::paths::retired::entry_path_tail(fname.cast()).cast() }
}

pub(super) unsafe fn concat_fnames(
    fname1: *const c_char,
    fname2: *const c_char,
    sep: bool,
) -> *mut c_char {
    // SAFETY: Caller passes valid NUL-terminated path C strings.
    unsafe { crate::paths::retired::entry_concat_fnames(fname1.cast(), fname2.cast(), sep).cast() }
}

pub(super) unsafe fn path_fix_case(name: *mut c_char) {
    // SAFETY: Caller passes a valid mutable NUL-terminated path C string.
    unsafe { crate::paths::retired::entry_path_fix_case(name.cast()) }
}

use crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuffchar_readbuff as stuffcharReadbuff;

#[cfg(unix)]
use crate::ffi::libc_ext::tcdrain;
use crate::ffi::libc_ext::{fprintf, fputs, setbuf, stderr, stdout, strcasecmp, strncasecmp};
pub(super) use crate::options::option_retired::c_reset_modifiable as reset_modifiable;
use crate::options::option_retired::{
    c_set_option_direct as set_option_direct,
    c_set_option_value_give_err as set_option_value_give_err, c_set_options_bin as set_options_bin,
};
use crate::runtime_rs::uv::error::UvError;
use crate::upcalls_l2_storage::{
    reovim_upcall_l2s_bufref_valid as bufref_valid, reovim_upcall_l2s_set_bufref as set_bufref,
};
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_alist_add as alist_add, reovim_upcall_l4e_alist_name as alist_name,
};
#[cfg(all(feature = "nvim-main", not(test)))]
use crate::upcalls_l5_input::reovim_upcall_l5i_nm_normal_enter as normal_enter;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later as redraw_all_later;

pub(super) unsafe fn get_global_lstate() -> *mut c_void {
    // SAFETY: Main thread access to global Lua state.
    unsafe { crate::upcalls::reovim_lua_get_global().cast() }
}

#[inline]
fn optval_bool(value: bool) -> OptVal {
    OptVal {
        kind: OPT_VAL_BOOLEAN,
        data: OptValData {
            boolean: i32::from(value),
        },
    }
}

#[inline]
fn optval_number(value: i64) -> OptVal {
    OptVal {
        kind: OPT_VAL_NUMBER,
        data: OptValData { number: value },
    }
}

#[inline]
unsafe fn optval_cstr(value: *const c_char) -> OptVal {
    // SAFETY: Caller passes a valid NUL-terminated C string (or NULL, handled by `cstr_as_string`).
    let s = unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_entry_cstr_as_string(value.cast()) };
    OptVal {
        kind: OPT_VAL_STRING,
        data: OptValData {
            string: NvimString {
                data: s.data.cast(),
                size: s.size,
            },
        },
    }
}

fn scan_error_message(kind: c_int) -> Option<&'static core::ffi::CStr> {
    const MESSAGES: [&core::ffi::CStr; 6] = [
        ERR_ARG_MISSING,
        ERR_OPT_GARBAGE,
        ERR_OPT_UNKNOWN,
        ERR_TOO_MANY_ARGS,
        ERR_EXTRA_CMD,
        ERR_EMBED_CONFLICT,
    ];
    usize::try_from(kind)
        .ok()
        .and_then(|idx| MESSAGES.get(idx).copied())
}

#[inline]
fn compute_message_row(rows: c_int, cmdheight: i64) -> c_int {
    debug_assert!(
        cmdheight >= 0
            && i64::from(rows) >= cmdheight
            && i64::from(rows) - cmdheight <= i64::from(i32::MAX)
    );
    rows - (cmdheight as c_int)
}

#[inline]
fn script_output_open_mode(append: bool) -> &'static core::ffi::CStr {
    if append { c"ab" } else { c"wb" }
}

#[inline]
fn has_unnamed_clipboard_flag(flags: u32) -> bool {
    (flags & (K_OPT_CB_FLAG_UNNAMED | K_OPT_CB_FLAG_UNNAMEDPLUS)) != 0
}

#[inline]
fn exit_buffer_event_id(unload: bool) -> c_int {
    if unload {
        EVENT_BUFUNLOAD
    } else {
        EVENT_BUFWINLEAVE
    }
}

#[inline]
fn exit_vimleave_event_id(pre: bool) -> c_int {
    if pre {
        EVENT_VIMLEAVEPRE
    } else {
        EVENT_VIMLEAVE
    }
}

pub(super) unsafe fn startup_time_msg(message: *const c_char) {
    // SAFETY: Reading `time_fd` on main thread; `message` is a valid NUL-terminated C string.
    unsafe {
        if !(*globals_retired::time_fd
            .get()
            .cast_const()
            .cast::<*mut c_void>())
        .is_null()
        {
            crate::upcalls_l4_eval::reovim_upcall_l4e_time_msg(message.cast(), ptr::null());
        }
    }
}

pub(super) unsafe fn startup_stricmp(left: *const c_char, right: *const c_char) -> c_int {
    // SAFETY: Caller passes valid NUL-terminated C strings.
    unsafe { strcasecmp(left.cast(), right.cast()) }
}

pub(super) unsafe fn startup_config_dirs() -> *mut c_char {
    // SAFETY: `K_XDG_CONFIG_DIRS` is a valid XDG variable index.
    unsafe { crate::environment::stdpaths::entry_stdpaths_get_xdg_var(K_XDG_CONFIG_DIRS).cast() }
}

pub(super) unsafe fn startup_conflict(lua: *const c_char, vim: *const c_char) {
    // SAFETY: Format string has two `%s` specifiers matching the two valid C string arguments.
    unsafe {
        crate::message::semsg_fmt(
            ERR_CONFLICTING_CONFIGS.as_ptr().cast(),
            &[
                crate::message::FormatArg::Str(lua.cast()),
                crate::message::FormatArg::Str(vim.cast()),
            ],
        );
    }
}

pub(super) unsafe fn startup_same_vimrc(path: *mut c_char) -> bool {
    // SAFETY: Both paths are valid NUL-terminated C strings.
    unsafe {
        crate::paths::retired::entry_path_full_compare(
            c".nvimrc".as_ptr().cast_mut().cast(),
            path.cast(),
            false,
            true,
        ) == K_EQUAL_FILES
    }
}

pub(super) unsafe fn startup_unreadable(vimrc: *const c_char) {
    // SAFETY: Format string has one `%s` specifier matching the valid C string argument.
    unsafe {
        crate::message::semsg_fmt(
            ERR_CANNOT_READ.as_ptr().cast(),
            &[crate::message::FormatArg::Str(vimrc.cast())],
        );
    }
}

pub(super) unsafe fn startup_cursor() -> *mut c_int {
    // SAFETY: `curwin` is initialized during startup and `WIN_W_CURSOR_LNUM` is its cursor line offset.
    unsafe {
        let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
        curwin.add(WIN_W_CURSOR_LNUM).cast()
    }
}

pub(super) unsafe fn startup_set_errorfile(name: *mut c_char) {
    // SAFETY: `name` is a valid NUL-terminated C string and `K_OPT_ERRORFILE` is a string option.
    unsafe {
        set_option_direct(K_OPT_ERRORFILE, optval_cstr(name), 0, SID_CARG);
    }
}

pub(super) unsafe fn startup_connect(
    tcp: bool,
    address: *mut c_char,
    rpc: bool,
    timeout: c_int,
    error: *mut *const c_char,
) -> u64 {
    // SAFETY: Caller supplies valid `address` C string and writable `error` out-pointer.
    unsafe {
        crate::event::channel::retired::channel_connect(
            tcp,
            address.cast(),
            rpc,
            callback_reader_init(),
            timeout,
            error.cast(),
        )
    }
}

pub(super) unsafe fn startup_set_shortmess(value: *mut c_char) {
    // SAFETY: `value` is a valid NUL-terminated C string and `K_OPT_SHORTMESS` is a string option.
    unsafe {
        set_option_value_give_err(K_OPT_SHORTMESS, optval_cstr(value), 0);
    }
}

unsafe extern "C" fn event_teardown() -> bool {
    // SAFETY: `main_loop` is initialized before teardown and `LOOP_EVENTS_OFFSET` is its events queue field.
    unsafe {
        let events = *(globals_retired::main_loop
            .get()
            .cast_const()
            .cast::<u8>()
            .add(LOOP_EVENTS_OFFSET)
            .cast::<*mut c_void>());
        reovim_event_teardown(globals_retired::main_loop.get().cast(), events)
    }
}

unsafe extern "C" fn reovim_exit_drain_output() {
    // SAFETY: Reading TTY flags on main thread and draining standard file descriptors 1 and 2.
    unsafe {
        if *globals_retired::stdout_isatty
            .get()
            .cast_const()
            .cast::<bool>()
        {
            tcdrain(1);
        }
        if *globals_retired::stderr_isatty
            .get()
            .cast_const()
            .cast::<bool>()
        {
            tcdrain(2);
        }
    }
}

pub(super) unsafe fn scan_compare(s: *const c_char, name: *const c_char, size: usize) -> c_int {
    // SAFETY: Caller passes valid NUL-terminated C strings for `strncasecmp`.
    unsafe { strncasecmp(s.cast(), name.cast(), size) }
}

pub(super) unsafe fn scan_set_bool(option: c_int, value: bool) {
    // SAFETY: Caller passes a valid boolean option ID.
    unsafe {
        set_option_value_give_err(option, optval_bool(value), 0);
    }
}

pub(super) unsafe fn scan_set_string(option: c_int, value: *const c_char) {
    // SAFETY: Caller passes a valid string option ID and NUL-terminated C string.
    unsafe {
        set_option_value_give_err(option, optval_cstr(value), 0);
    }
}

pub(super) unsafe fn scan_set_height(height: c_int) {
    // SAFETY: `K_OPT_WINDOW` is a valid numeric option ID.
    unsafe {
        set_option_value_give_err(K_OPT_WINDOW, optval_number(i64::from(height)), 0);
    }
}

pub(super) unsafe fn scan_binary() {
    // SAFETY: `curbuf` is initialized and `BUF_B_P_BIN` is its `b_p_bin` integer field.
    unsafe {
        let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
        let bin_ptr = curbuf.add(BUF_B_P_BIN).cast::<c_int>();
        set_options_bin(*bin_ptr, 1, 0);
        *bin_ptr = 1;
    }
}

pub(super) unsafe fn scan_buffer_readonly() {
    // SAFETY: `curbuf` is initialized and `BUF_B_P_RO` is its `b_p_ro` integer field.
    unsafe {
        let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
        *curbuf.add(BUF_B_P_RO).cast::<c_int>() = 1;
    }
}

pub(super) unsafe fn scan_api_info() {
    // SAFETY: Writes immutable API metadata bytes to stdout fd 1 and reports any OS write error.
    unsafe {
        let data = crate::upcalls_l6_api::reovim_upcall_l6a_entry_api_metadata_raw();
        let written = crate::filesystem::descriptors::os_write(1, data.data, data.size, false);
        if written < 0 {
            crate::message::semsg_fmt(
                c"E5420: Failed to write to file: %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str(
                    UvError(written as c_int).message_ptr().cast(),
                )],
            );
        }
    }
}

pub(super) unsafe fn scan_error(kind: c_int, opt: *const c_char, arg: *const c_char) -> ! {
    // SAFETY: `opt` and `arg` are valid NUL-terminated C strings; `IObuff` has capacity `IOSIZE`.
    unsafe {
        if kind == 6 {
            crate::message::format_to_buf(
                globals_retired::IObuff.get().cast(),
                IOSIZE,
                c"Attempt to open script file again: \"%s %s\"\n"
                    .as_ptr()
                    .cast(),
                &[
                    crate::message::FormatArg::Str(opt.cast()),
                    crate::message::FormatArg::Str(arg.cast()),
                ],
            );
            fprintf(
                c_stderr(),
                c"%s".as_ptr().cast(),
                globals_retired::IObuff.get().cast_const().cast::<c_char>(),
            );
            os_exit(2);
        }
        let msg = scan_error_message(kind).unwrap_or(ERR_OPT_UNKNOWN);
        diagnostics::mainerr(msg.as_ptr(), opt, ptr::null())
    }
}

pub(super) unsafe fn scan_reserve_argument() {
    // SAFETY: `global_alist` is a valid global `garray_T` on the main thread.
    unsafe {
        crate::garray::ga_grow(globals_retired::global_alist.get().cast(), 1);
    }
}

pub(super) unsafe fn scan_first_argument() -> *const c_char {
    // SAFETY: `global_alist` is a valid global `garray_T`; when `len > 0`, `data` at offset 16 points to entries.
    unsafe {
        let len = *(globals_retired::global_alist
            .get()
            .cast_const()
            .cast::<c_int>());
        if len > 0 {
            let data = *(globals_retired::global_alist
                .get()
                .cast_const()
                .cast::<u8>()
                .add(16)
                .cast::<*mut u8>());
            alist_name(data.cast()).cast()
        } else {
            ptr::null()
        }
    }
}

pub(super) unsafe fn scan_add_argument(name: *mut c_char, flag: c_int) {
    // SAFETY: `global_alist` is initialized and `name` is a valid NUL-terminated C string.
    unsafe {
        alist_add(
            globals_retired::global_alist.get().cast(),
            name.cast(),
            flag,
        );
    }
}

pub(super) unsafe fn scan_swapcommand(command: *const c_char, len: isize) {
    // SAFETY: Caller passes valid `command` C string and length for `v:swapcommand`.
    unsafe {
        set_vim_var_string(VV_SWAPCOMMAND, command, len);
    }
}

pub(super) unsafe fn entry_equal_arg(a: *const c_char, b: *const c_char) -> bool {
    // SAFETY: Caller passes valid NUL-terminated C strings.
    unsafe { strcasecmp(a.cast(), b.cast()) == 0 }
}

pub(super) unsafe fn entry_missing_lua_arg(arg: *mut c_char) {
    // SAFETY: `arg` is a valid NUL-terminated C string.
    unsafe {
        diagnostics::print_mainerr(ERR_ARG_MISSING.as_ptr(), arg, ptr::null());
    }
}

pub(super) unsafe fn entry_stderr_text(message: *const c_char) {
    // SAFETY: `message` is a valid NUL-terminated C string.
    unsafe {
        fputs(message.cast(), c_stderr());
    }
}

pub(super) unsafe fn entry_stdio_channel() -> bool {
    // SAFETY: Opens the stdio channel on the main thread with an initialized `CallbackReader`.
    unsafe {
        let mut error: *const u8 = ptr::null();
        crate::event::channel::retired::channel_from_stdio(true, callback_reader_init(), &mut error)
            != 0
    }
}

pub(super) unsafe fn entry_has_files() -> bool {
    // SAFETY: `global_alist` starts with its `ga_len: c_int` field.
    unsafe {
        *(globals_retired::global_alist
            .get()
            .cast_const()
            .cast::<c_int>())
            > 0
    }
}

pub(super) unsafe fn entry_has_terminal() -> bool {
    // SAFETY: Reading TTY flags initialized during startup on the main thread.
    unsafe {
        *globals_retired::stdin_isatty
            .get()
            .cast_const()
            .cast::<bool>()
            || *globals_retired::stdout_isatty
                .get()
                .cast_const()
                .cast::<bool>()
            || *globals_retired::stderr_isatty
                .get()
                .cast_const()
                .cast::<bool>()
    }
}

pub(super) unsafe fn entry_program_path() -> *const c_char {
    // SAFETY: `VV_PROGPATH` is a valid string vim variable index.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(VV_PROGPATH).cast() }
}

pub(super) unsafe fn entry_server_error() {
    // SAFETY: `IObuff` contains a NUL-terminated error message prepared by the caller.
    unsafe {
        diagnostics::mainerr(
            globals_retired::IObuff.get().cast_const().cast(),
            ptr::null(),
            ptr::null(),
        );
    }
}

pub(super) unsafe fn entry_unbuffer_stdout() {
    // SAFETY: Disabling buffering on `stdout` before output is valid on the main thread.
    unsafe {
        setbuf(c_stdout(), ptr::null_mut());
    }
}

pub(super) unsafe fn entry_set_message_row() {
    // SAFETY: `Rows`, `p_ch`, `cmdline_row`, and `msg_row` are main-thread startup globals.
    unsafe {
        let rows = *globals_retired::Rows.get().cast_const().cast::<c_int>();
        let p_ch = *globals_retired::p_ch.get().cast_const().cast::<i64>();
        let row = compute_message_row(rows, p_ch);
        *globals_retired::cmdline_row.get().cast::<c_int>() = row;
        *globals_retired::msg_row.get().cast::<c_int>() = row;
    }
}

pub(super) unsafe fn entry_save_window_height() {
    // SAFETY: `firstwin` is an initialized `win_T*` on the main thread.
    unsafe {
        let Some(firstwin) = WindowRef::from_raw(
            *globals_retired::firstwin
                .get()
                .cast_const()
                .cast::<*mut c_void>(),
        ) else {
            return;
        };
        let height = firstwin.read(win::HEIGHT);
        firstwin.write(win::PREV_HEIGHT, height);
    }
}

pub(super) unsafe fn entry_open_script_output(path: *mut c_char, append: bool) -> bool {
    // SAFETY: `path` is a valid NUL-terminated path C string; stores resulting `FILE*` in `scriptout`.
    unsafe {
        let fp = crate::filesystem::descriptors::reovim_os_fopen(
            path.cast(),
            script_output_open_mode(append).as_ptr().cast(),
        );
        *globals_retired::scriptout.get().cast::<*mut c_void>() = fp;
        !fp.is_null()
    }
}

pub(super) unsafe fn entry_script_output_error(path: *mut c_char) {
    // SAFETY: `path` is a valid NUL-terminated C string matching the `%s` format specifier.
    unsafe {
        fprintf(
            c_stderr(),
            c"Cannot open for script output: \"".as_ptr().cast(),
        );
        fprintf(c_stderr(), c"%s\"\n".as_ptr().cast(), path);
    }
}

pub(super) unsafe fn entry_mark_init() {
    // SAFETY: `VV_VIM_DID_INIT` is a valid numeric vim variable index.
    unsafe {
        set_vim_var_nr(VV_VIM_DID_INIT, 1);
    }
}

pub(super) unsafe fn entry_list_swap_files() {
    // SAFETY: `recover_names` accepts NULL pointers when listing swap files with `list=true`.
    unsafe {
        crate::upcalls_l2_storage::reovim_upcall_l2s_recover_names(
            ptr::null_mut(),
            true,
            ptr::null_mut(),
            0,
            ptr::null_mut(),
        );
    }
}

// Direct Rust owners for helpers retired from the C side.
use crate::upcalls_l2::reovim_upcall_l2_diff_win_options as diff_win_options;
use crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr as set_vim_var_nr;
unsafe fn set_vim_var_string(idx: c_int, val: *const c_char, len: isize) {
    // SAFETY: Caller passes a valid vim variable index and C string/length pair.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(idx, val.cast(), len) }
}
unsafe fn get_vim_var_list(idx: c_int) -> *mut c_void {
    // SAFETY: Caller passes a valid list vim variable index.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_list(idx).cast() }
}
unsafe fn init_oldfiles_list() {
    // SAFETY: Allocates an empty vim list and assigns it to `v:oldfiles`.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_vim_var_list(
            VV_OLDFILES,
            crate::value::tv_list_alloc(0),
        )
    }
}
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later as redraw_later;

pub(super) unsafe fn entry_oldfiles_missing() -> bool {
    // SAFETY: `VV_OLDFILES` is a valid list vim variable index.
    unsafe { get_vim_var_list(VV_OLDFILES).is_null() }
}

pub(super) unsafe fn entry_init_oldfiles() {
    // SAFETY: Main-thread initialization of `v:oldfiles`.
    unsafe {
        init_oldfiles_list();
    }
}

pub(super) unsafe fn entry_redraw_window() {
    // SAFETY: `curwin` is an initialized `win_T*` on the main thread.
    unsafe {
        let curwin = *globals_retired::curwin
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        redraw_later(curwin, UPD_VALID);
    }
}

pub(super) unsafe fn entry_clear_swap_command() {
    // SAFETY: Clearing `v:swapcommand` with NULL and `-1` is supported by `set_vim_var_string`.
    unsafe {
        set_vim_var_string(VV_SWAPCOMMAND, ptr::null(), -1);
    }
}

pub(super) unsafe fn entry_last_line() {
    // SAFETY: `curbuf` and `curwin` are initialized during startup on the main thread.
    unsafe {
        let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
        let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
        let line_count = *curbuf.add(BUF_ML_LINE_COUNT).cast::<c_int>();
        *curwin.add(WIN_W_CURSOR_LNUM).cast::<c_int>() = line_count;
    }
}

pub(super) unsafe fn entry_buf_enter() {
    // SAFETY: `curbuf` is an initialized `buf_T*` on the main thread.
    unsafe {
        let curbuf = *globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        crate::autocmd::apply_autocmds(EVENT_BUFENTER, ptr::null(), ptr::null(), false, curbuf);
    }
}

pub(super) unsafe fn entry_first_error() {
    // SAFETY: Jumping to the first quickfix error with NULL `qi` uses the global quickfix list.
    unsafe {
        crate::upcalls_l3::reovim_upcall_l3_qf_jump(ptr::null_mut(), 0, 0, 0);
    }
}

pub(super) unsafe fn entry_diff_first_window() {
    // SAFETY: `firstwin` is an initialized `win_T*` on the main thread.
    unsafe {
        let firstwin = *globals_retired::firstwin
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        diff_win_options(firstwin, false);
    }
}

pub(super) unsafe fn entry_diff_window_valid(window: *mut c_void) -> bool {
    // SAFETY: Caller passes a live `win_T*` (or NULL, which is treated as invalid).
    unsafe {
        let Some(win_ref) = WindowRef::from_raw(window) else {
            return false;
        };
        *win_ref
            .as_ptr()
            .cast::<u8>()
            .add(WIN_W_ARG_IDX_INVALID)
            .cast::<c_int>()
            == 0
    }
}

pub(super) unsafe fn entry_next_window(window: *mut c_void) -> *mut c_void {
    // SAFETY: Caller passes a live `win_T*` (or NULL).
    unsafe {
        WindowRef::from_raw(window).map_or(ptr::null_mut(), |win_ref| win_ref.read(win::NEXT))
    }
}

pub(super) unsafe fn entry_redraw_all() {
    // SAFETY: Marking all windows for redraw on the main thread.
    unsafe {
        redraw_all_later(UPD_NOT_VALID);
    }
}

pub(super) unsafe fn entry_vim_enter() {
    // SAFETY: `curbuf` is initialized and `VV_VIM_DID_ENTER` is a valid numeric vim variable index.
    unsafe {
        set_vim_var_nr(VV_VIM_DID_ENTER, 1);
        let curbuf = *globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        crate::autocmd::apply_autocmds(EVENT_VIMENTER, ptr::null(), ptr::null(), false, curbuf);
    }
}

pub(super) unsafe fn entry_scrollbound_diff() -> bool {
    // SAFETY: `curwin` is an initialized `win_T*` on the main thread.
    unsafe {
        let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
        *curwin.add(WIN_W_P_DIFF).cast::<c_int>() != 0
            && *curwin.add(WIN_W_P_SCB).cast::<c_int>() != 0
    }
}

pub(super) unsafe fn entry_stuff_nop() {
    // SAFETY: Stuffing `K_NOP` into the read buffer on the main thread.
    unsafe {
        stuffcharReadbuff(K_NOP);
    }
}

pub(super) unsafe fn entry_unnamed_clipboard() -> bool {
    // SAFETY: Reading `cb_flags` global on the main thread.
    unsafe {
        has_unnamed_clipboard_flag(*globals_retired::cb_flags.get().cast_const().cast::<u32>())
    }
}

// ============================================================================
// Exported C ABI functions (22/22 from neovim/src/nvim/main.c)
// ============================================================================

pub unsafe extern "C" fn event_init() {
    // SAFETY: `main_loop` and `resize_events` are static globals initialized on the main thread.
    unsafe {
        let events_ptr = globals_retired::main_loop
            .get()
            .cast_const()
            .cast::<u8>()
            .add(LOOP_EVENTS_OFFSET)
            .cast::<*mut c_void>();
        reovim_event_init(
            globals_retired::main_loop.get().cast(),
            events_ptr,
            globals_retired::resize_events.get().cast(),
        );
        startup_time_msg(c"event init".as_ptr());
    }
}

pub unsafe extern "C" fn early_init(paramp: *mut StartupParams) {
    // SAFETY: `paramp` is either NULL or points to a valid `StartupParams`; `argv0_storage` is main-thread global.
    unsafe {
        crate::key_trace::init();
        early::early_init(!paramp.is_null() && (*paramp).clean, *argv0_storage.get());
    }
}

#[cfg(all(feature = "nvim-main", not(test)))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    // SAFETY: OS entry point passes valid `argc`/`argv` with `argv[0]` readable; `StartupParams` is POD.
    unsafe {
        *argv0_storage.get() = *argv;
        let mut params: StartupParams = MaybeUninit::zeroed().assume_init();
        entry::main_entry(argc, argv, &mut params);
        startup_time_msg(c"before starting main loop".as_ptr());
        normal_enter(false, false);
        0
    }
}

pub unsafe extern "C" fn os_exit(r: c_int) -> ! {
    // SAFETY: Flushes trace and runs main-thread exit teardown callbacks before terminating process.
    unsafe {
        crate::key_trace::flush();
        let code = reovim_os_exit(r, event_teardown, reovim_exit_drain_output);
        std::process::exit(code)
    }
}

pub unsafe extern "C" fn getout(exitval: c_int) -> ! {
    // SAFETY: Runs main-thread `reovim_getout` sequence and terminates via `os_exit`.
    unsafe {
        debug_assert!(
            *globals_retired::ui_client_channel_id
                .get()
                .cast_const()
                .cast::<u64>()
                == 0
        );
        let code = reovim_getout(exitval);
        os_exit(code)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn preserve_exit(errmsg: *const c_char) -> ! {
    // SAFETY: Caller passes a valid NUL-terminated error message (or NULL).
    unsafe { reovim_preserve_exit(errmsg) }
}

pub unsafe extern "C" fn reovim_exit_set_status(status: c_int) {
    // SAFETY: `VV_EXITING` is a valid numeric vim variable index.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_type(VV_EXITING, VAR_NUMBER);
        set_vim_var_nr(VV_EXITING, i64::from(status));
    }
}

pub unsafe extern "C" fn reovim_exit_reason_empty() -> bool {
    // SAFETY: `v_get_str(VV_EXITREASON)` returns a non-null NUL-terminated string.
    unsafe { *crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(VV_EXITREASON) == 0 }
}

pub unsafe extern "C" fn reovim_exit_set_quit_reason() {
    // SAFETY: `c"quit"` has length 4 and `VV_EXITREASON` is a valid string vim variable index.
    unsafe {
        set_vim_var_string(VV_EXITREASON, c"quit".as_ptr(), 4);
    }
}

pub unsafe extern "C" fn reovim_exit_next_tab(handle: *mut c_void) -> *mut c_void {
    // SAFETY: Caller passes a live `tabpage_T*` (or NULL).
    unsafe { TabpageRef::from_raw(handle).map_or(ptr::null_mut(), |tp| tp.read(tab::NEXT)) }
}

pub unsafe extern "C" fn reovim_exit_first_window(handle: *mut c_void) -> *mut c_void {
    // SAFETY: Caller passes a live `tabpage_T*` (or NULL); `curtab` and `firstwin` are main-thread globals.
    unsafe {
        let Some(tp) = TabpageRef::from_raw(handle) else {
            return ptr::null_mut();
        };
        if tp.as_ptr()
            == *globals_retired::curtab
                .get()
                .cast_const()
                .cast::<*mut c_void>()
        {
            *globals_retired::firstwin
                .get()
                .cast_const()
                .cast::<*mut c_void>()
        } else {
            *tp.as_ptr()
                .cast::<u8>()
                .add(TAB_TP_FIRSTWIN)
                .cast::<*mut c_void>()
        }
    }
}

pub unsafe extern "C" fn reovim_exit_next_window(window: *mut c_void) -> *mut c_void {
    // SAFETY: Caller passes a live `win_T*` (or NULL).
    unsafe {
        WindowRef::from_raw(window).map_or(ptr::null_mut(), |win_ref| win_ref.read(win::NEXT))
    }
}

pub unsafe extern "C" fn reovim_exit_window_buffer(window: *mut c_void) -> *mut c_void {
    // SAFETY: Caller passes a live `win_T*` (or NULL).
    unsafe {
        WindowRef::from_raw(window).map_or(ptr::null_mut(), |win_ref| win_ref.read(win::BUFFER))
    }
}

pub unsafe extern "C" fn reovim_exit_next_buffer(buffer: *mut c_void) -> *mut c_void {
    // SAFETY: Caller passes a live `buf_T*` (or NULL).
    unsafe {
        BufferRef::from_raw(buffer).map_or(ptr::null_mut(), |buf_ref| buf_ref.read(buf::NEXT))
    }
}

pub unsafe extern "C" fn reovim_exit_buffer_loaded(buffer: *mut c_void) -> bool {
    // SAFETY: Caller passes a live `buf_T*` (or NULL).
    unsafe {
        let Some(buf_ref) = BufferRef::from_raw(buffer) else {
            return false;
        };
        !(*buf_ref
            .as_ptr()
            .cast::<u8>()
            .add(BUF_ML_MFP)
            .cast::<*mut c_void>())
        .is_null()
    }
}

pub unsafe extern "C" fn reovim_exit_buffer_has_swap(buffer: *mut c_void) -> bool {
    // SAFETY: Caller passes a live `buf_T*` (or NULL); when `b_ml.ml_mfp` is non-null, `mf_fname` is readable.
    unsafe {
        let Some(buf_ref) = BufferRef::from_raw(buffer) else {
            return false;
        };
        let mfp = *buf_ref
            .as_ptr()
            .cast::<u8>()
            .add(BUF_ML_MFP)
            .cast::<*mut u8>();
        !mfp.is_null() && !(*mfp.add(MEMFILE_MF_FNAME).cast::<*mut c_char>()).is_null()
    }
}

pub unsafe extern "C" fn reovim_exit_changedtick(buffer: *mut c_void) -> i64 {
    // SAFETY: Caller passes a live `buf_T*`.
    unsafe { BufferRef::from_raw(buffer).map_or(-1, |buf_ref| buf_ref.read(buf::CHANGEDTICK)) }
}

pub unsafe extern "C" fn reovim_exit_buffer_event(buffer: *mut c_void, unload: bool) -> bool {
    // SAFETY: Caller passes a live `buf_T*`; `bufref` holds the 16-byte `bufref_T` struct.
    unsafe {
        let Some(buf_ref) = BufferRef::from_raw(buffer) else {
            return false;
        };
        let mut bufref = [0u64; 2];
        set_bufref(bufref.as_mut_ptr().cast(), buf_ref.as_ptr());
        let fname = *buf_ref
            .as_ptr()
            .cast::<u8>()
            .add(BUF_B_FNAME)
            .cast::<*mut c_char>();
        crate::autocmd::apply_autocmds(
            exit_buffer_event_id(unload),
            fname.cast(),
            fname.cast(),
            false,
            buf_ref.as_ptr(),
        );
        bufref_valid(bufref.as_mut_ptr().cast())
    }
}

pub unsafe extern "C" fn reovim_exit_vimleave(pre: bool) {
    // SAFETY: `curbuf` is initialized on the main thread.
    unsafe {
        let curbuf = *globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        crate::autocmd::apply_autocmds(
            exit_vimleave_event_id(pre),
            ptr::null(),
            ptr::null(),
            false,
            curbuf,
        );
    }
}

pub unsafe extern "C" fn reovim_exit_shada_enabled() -> bool {
    // SAFETY: `p_shada` is a main-thread global string option pointer.
    unsafe {
        let p_shada = *globals_retired::p_shada
            .get()
            .cast_const()
            .cast::<*const c_char>();
        !p_shada.is_null() && *p_shada != 0
    }
}

pub unsafe extern "C" fn reovim_exit_restore_title() {
    // SAFETY: `p_titleold` is a main-thread global string option pointer.
    unsafe {
        let p_titleold = *globals_retired::p_titleold
            .get()
            .cast_const()
            .cast::<*const c_char>();
        let title =
            crate::upcalls_l6_api::reovim_upcall_l6a_entry_cstr_as_string(p_titleold.cast());
        crate::upcalls_l6_ui::reovim_upcall_l6u_c_set_title(title);
    }
}

pub unsafe extern "C" fn reovim_exit_stderr(message: *const c_char) {
    // SAFETY: Caller passes a valid NUL-terminated C string.
    unsafe {
        fputs(message.cast(), c_stderr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_reader_init_matches_empty_garray_layout() {
        let reader = callback_reader_init();
        assert_eq!(reader.callback.kind, 0);
        assert!(reader.dict.is_null());
        assert_eq!(reader.buffer.len, 0);
        assert_eq!(reader.buffer.maxlen, 0);
        assert_eq!(reader.buffer.itemsize, 0);
        assert_eq!(reader.buffer.growsize, 1);
        assert!(reader.buffer.data.is_null());
        assert!(!reader.eof);
        assert!(!reader.buffered);
        assert!(!reader.forward_error);
        assert!(reader.kind.is_null());
    }

    #[test]
    fn optval_builders_and_scan_helpers() {
        let b_true = optval_bool(true);
        assert_eq!(b_true.kind, OPT_VAL_BOOLEAN);
        // SAFETY: `kind == OPT_VAL_BOOLEAN` selects `boolean`.
        assert_eq!(unsafe { b_true.data.boolean }, 1);

        let b_false = optval_bool(false);
        assert_eq!(b_false.kind, OPT_VAL_BOOLEAN);
        // SAFETY: `kind == OPT_VAL_BOOLEAN` selects `boolean`.
        assert_eq!(unsafe { b_false.data.boolean }, 0);

        let num = optval_number(42);
        assert_eq!(num.kind, OPT_VAL_NUMBER);
        // SAFETY: `kind == OPT_VAL_NUMBER` selects `number`.
        assert_eq!(unsafe { num.data.number }, 42);

        assert_eq!(scan_error_message(0), Some(ERR_ARG_MISSING));
        assert_eq!(scan_error_message(5), Some(ERR_EMBED_CONFLICT));
        assert_eq!(scan_error_message(-1), None);
        assert_eq!(scan_error_message(6), None);
    }

    #[test]
    fn startup_and_exit_pure_helpers() {
        assert_eq!(compute_message_row(24, 1), 23);
        assert_eq!(compute_message_row(40, 0), 40);
        assert_eq!(script_output_open_mode(false), c"wb");
        assert_eq!(script_output_open_mode(true), c"ab");
        assert!(!has_unnamed_clipboard_flag(0));
        assert!(has_unnamed_clipboard_flag(K_OPT_CB_FLAG_UNNAMED));
        assert!(has_unnamed_clipboard_flag(K_OPT_CB_FLAG_UNNAMEDPLUS));
        assert_eq!(exit_buffer_event_id(true), EVENT_BUFUNLOAD);
        assert_eq!(exit_buffer_event_id(false), EVENT_BUFWINLEAVE);
        assert_eq!(exit_vimleave_event_id(true), EVENT_VIMLEAVEPRE);
        assert_eq!(exit_vimleave_event_id(false), EVENT_VIMLEAVE);
    }
}
