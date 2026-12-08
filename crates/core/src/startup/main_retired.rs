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
use core::ffi::{CStr, c_char, c_int, c_void};
use core::ptr;
use reovim_base::typed_refs::{LiveBuffer, MemfileTag, buf, memfile, win};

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

static ARGV0_STORAGE: std::sync::OnceLock<std::ffi::CString> = std::sync::OnceLock::new();

#[inline]
pub(super) fn argv0() -> Option<&'static CStr> {
    ARGV0_STORAGE.get().map(std::ffi::CString::as_c_str)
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

pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_os_isatty as os_isatty;
pub(super) fn diffopt_horizontal() -> bool {
    // SAFETY: Reading `diffopt_horizontal` flag has no preconditions.
    unsafe { crate::upcalls_l2::reovim_upcall_l2_diffopt_horizontal() }
}

pub(super) unsafe fn time_init(fname: *const c_char, proc_name: *const c_char) {
    // SAFETY: Caller passes valid NUL-terminated C strings (or NULL) for `time_init`.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_time_init(fname.cast(), proc_name.cast()) }
}

pub(super) fn time_start(mesg: &CStr) {
    // SAFETY: `mesg` is a valid NUL-terminated C string for `time_start`.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_time_start(mesg.as_ptr().cast()) }
}

pub(super) unsafe fn path_fix_case(name: *mut c_char) {
    // SAFETY: Caller passes a valid mutable NUL-terminated path C string.
    unsafe { crate::paths::retired::entry_path_fix_case(name.cast()) }
}

use crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuffchar_readbuff as stuffcharReadbuff;

#[cfg(unix)]
use crate::ffi::libc_ext::tcdrain;
use crate::ffi::libc_ext::{setbuf, stdout};
pub(super) use crate::options::option_retired::c_reset_modifiable as reset_modifiable;
use crate::options::option_retired::{
    c_set_option_direct as set_option_direct,
    c_set_option_value_give_err as set_option_value_give_err, c_set_options_bin as set_options_bin,
};
use crate::runtime_rs::uv::error::UvError;
use crate::upcalls_l2_storage::{
    reovim_upcall_l2s_bufref_valid as bufref_valid, reovim_upcall_l2s_set_bufref as set_bufref,
};
use crate::upcalls_l4_eval::reovim_upcall_l4e_alist_add as alist_add;
#[cfg(all(feature = "nvim-main", not(test)))]
use crate::upcalls_l5_input::reovim_upcall_l5i_nm_normal_enter as normal_enter;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later as redraw_all_later;

pub(super) fn get_global_lstate() -> *mut c_void {
    // SAFETY: Main thread access to global Lua state.
    unsafe { crate::upcalls::reovim_lua_get_global().cast() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OptionArg<'a> {
    Bool(bool),
    Number(i64),
    Str(Option<&'a CStr>),
}

impl OptionArg<'_> {
    #[inline]
    fn into_optval(self) -> OptVal {
        match self {
            Self::Bool(value) => OptVal {
                kind: OPT_VAL_BOOLEAN,
                data: OptValData {
                    boolean: i32::from(value),
                },
            },
            Self::Number(value) => OptVal {
                kind: OPT_VAL_NUMBER,
                data: OptValData { number: value },
            },
            Self::Str(value) => {
                let (data, size) = match value {
                    Some(cstr) => (cstr.as_ptr().cast_mut().cast(), cstr.to_bytes().len()),
                    None => (ptr::null_mut(), 0),
                };
                OptVal {
                    kind: OPT_VAL_STRING,
                    data: OptValData {
                        string: NvimString { data, size },
                    },
                }
            }
        }
    }
}

fn set_option_give_err(option: c_int, value: OptionArg<'_>) {
    // SAFETY: `option` is a valid option ID and `value` produces a valid `OptVal` whose borrowed string outlives the call.
    unsafe {
        set_option_value_give_err(option, value.into_optval(), 0);
    }
}

fn format_cstr_parts(parts: &[&[u8]]) -> Option<std::ffi::CString> {
    let total_len: usize = parts.iter().map(|part| part.len()).sum();
    let mut buf = Vec::with_capacity(total_len);
    for part in parts {
        buf.extend_from_slice(part);
    }
    std::ffi::CString::new(buf).ok()
}

fn write_stderr_parts(parts: &[&[u8]]) {
    use std::io::Write;
    let mut out = std::io::stderr();
    for part in parts {
        let _ = out.write_all(part);
    }
}

fn api_string_from_cstr(text: Option<&CStr>) -> crate::script::api_object::ApiString {
    match text {
        Some(cstr) => crate::script::api_object::ApiString {
            data: cstr.as_ptr().cast_mut().cast(),
            size: cstr.to_bytes().len(),
        },
        None => crate::script::api_object::empty_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScanError {
    Missing,
    Garbage,
    Unknown,
    TooManyFiles,
    ExtraCommand,
    EmbedConflict,
    DuplicateScript,
}

fn scan_error_message(kind: ScanError) -> Option<&'static core::ffi::CStr> {
    match kind {
        ScanError::Missing => Some(ERR_ARG_MISSING),
        ScanError::Garbage => Some(ERR_OPT_GARBAGE),
        ScanError::Unknown => Some(ERR_OPT_UNKNOWN),
        ScanError::TooManyFiles => Some(ERR_TOO_MANY_ARGS),
        ScanError::ExtraCommand => Some(ERR_EXTRA_CMD),
        ScanError::EmbedConflict => Some(ERR_EMBED_CONFLICT),
        ScanError::DuplicateScript => None,
    }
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

pub(super) fn startup_time_msg(message: &CStr) {
    // SAFETY: Reading `time_fd` on main thread; `message` is a valid NUL-terminated C string.
    unsafe {
        if !(*globals_retired::time_fd
            .get()
            .cast_const()
            .cast::<*mut c_void>())
        .is_null()
        {
            crate::upcalls_features::reovim_upcall_feat_prof_time_msg(
                message.as_ptr().cast(),
                ptr::null(),
            );
        }
    }
}

pub(super) fn startup_config_dirs() -> Option<Vec<u8>> {
    crate::environment::stdpaths::stdpaths_get_xdg_var_bytes(K_XDG_CONFIG_DIRS as usize)
}

pub(super) fn startup_conflict(lua: &CStr, vim: &CStr) {
    if let Some(cstr) = format_cstr_parts(&[
        b"E5422: Conflicting configs: \"",
        lua.to_bytes(),
        b"\" \"",
        vim.to_bytes(),
        b"\"",
    ]) {
        crate::message::emsg_cstr(&cstr);
    }
}

#[cfg(unix)]
pub(super) fn startup_same_vimrc(path: &CStr) -> bool {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let Ok(a) = std::fs::metadata(".nvimrc") else {
        return false;
    };
    let Ok(b) = std::fs::metadata(OsStr::from_bytes(path.to_bytes())) else {
        return false;
    };
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(unix))]
pub(super) fn startup_same_vimrc(path: &CStr) -> bool {
    // SAFETY: Both paths are valid NUL-terminated CStr references.
    unsafe {
        crate::paths::retired::entry_path_full_compare(
            c".nvimrc".as_ptr().cast_mut().cast(),
            path.as_ptr().cast_mut().cast(),
            false,
            true,
        ) == 1
    }
}

pub(super) fn startup_unreadable(vimrc: &CStr) {
    if let Some(cstr) = format_cstr_parts(&[b"E282: Cannot read from \"", vimrc.to_bytes(), b"\""])
    {
        crate::message::emsg_cstr(&cstr);
    }
}

pub(super) fn startup_cursor_lnum() -> c_int {
    crate::value::window::host::curwin_live().map_or(0, |w| w.read(win::CURSOR).line)
}

pub(super) fn set_startup_cursor_lnum(lnum: c_int) {
    if let Some(mut w) = crate::value::window::host::curwin_live_mut() {
        let mut cursor = w.read(win::CURSOR);
        cursor.line = lnum;
        w.write(win::CURSOR, cursor);
    }
}

pub(super) fn startup_set_errorfile(name: &CStr) {
    // SAFETY: `name` is a valid NUL-terminated CStr and `K_OPT_ERRORFILE` is a string option.
    unsafe {
        set_option_direct(
            K_OPT_ERRORFILE,
            OptionArg::Str(Some(name)).into_optval(),
            0,
            SID_CARG,
        );
    }
}

pub(super) fn startup_connect(
    tcp: bool,
    address: &CStr,
    rpc: bool,
    timeout: c_int,
) -> Result<u64, *const c_char> {
    let mut error: *const c_char = ptr::null();
    // SAFETY: `address` is a valid NUL-terminated CStr and `error` is a local writable out-pointer.
    let id = unsafe {
        crate::event::channel::retired::channel_connect(
            tcp,
            address.as_ptr().cast_mut().cast(),
            rpc,
            callback_reader_init(),
            timeout,
            core::ptr::from_mut(&mut error).cast(),
        )
    };
    if error.is_null() { Ok(id) } else { Err(error) }
}

pub(super) fn startup_set_shortmess(value: &CStr) {
    set_option_give_err(K_OPT_SHORTMESS, OptionArg::Str(Some(value)));
}

fn event_teardown() -> bool {
    reovim_event_teardown()
}

fn stderr_isatty() -> bool {
    // SAFETY: Reading `stderr_isatty` initialized during startup on the main thread.
    unsafe {
        *globals_retired::stderr_isatty
            .get()
            .cast_const()
            .cast::<bool>()
    }
}

#[cfg(unix)]
fn drain_tty_fd(fd: c_int) {
    // SAFETY: `fd` is an open standard descriptor (`1` or `2`) verified to be a TTY.
    unsafe {
        tcdrain(fd);
    }
}

#[cfg(not(unix))]
fn drain_tty_fd(_fd: c_int) {}

fn reovim_exit_drain_output() {
    if reovim_base::editor_globals::stdout_isatty() {
        drain_tty_fd(1);
    }
    if stderr_isatty() {
        drain_tty_fd(2);
    }
}

pub(super) fn scan_set_bool(option: c_int, value: bool) {
    set_option_give_err(option, OptionArg::Bool(value));
}

pub(super) fn scan_set_string(option: c_int, value: Option<&CStr>) {
    set_option_give_err(option, OptionArg::Str(value));
}

pub(super) fn scan_set_height(height: c_int) {
    set_option_give_err(K_OPT_WINDOW, OptionArg::Number(i64::from(height)));
}

pub(super) fn scan_binary() {
    let Some(mut curbuf) = crate::value::window::host::curbuf_live_mut() else {
        return;
    };
    let prev = curbuf.read(buf::BINARY);
    // SAFETY: `curbuf` is initialized on the main thread; `set_options_bin` updates binary-mode options.
    unsafe {
        set_options_bin(prev, 1, 0);
    }
    curbuf.write(buf::BINARY, 1);
}

pub(super) fn scan_buffer_readonly() {
    if let Some(mut curbuf) = crate::value::window::host::curbuf_live_mut() {
        curbuf.write(buf::READONLY, 1);
    }
}

pub(super) fn scan_api_info() {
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

pub(super) fn scan_error(kind: ScanError, opt: Option<&CStr>, arg: Option<&CStr>) -> ! {
    if kind == ScanError::DuplicateScript {
        write_stderr_parts(&[
            b"Attempt to open script file again: \"",
            opt.map_or(b"", CStr::to_bytes),
            b" ",
            arg.map_or(b"", CStr::to_bytes),
            b"\"\n",
        ]);
        exit_process(2)
    }
    let msg = scan_error_message(kind).unwrap_or(ERR_OPT_UNKNOWN);
    diagnostics::mainerr(msg, opt, None)
}

pub(super) fn scan_reserve_argument() {
    super::params::with_global_alist_mut(|alist| alist.reserve(1));
}

pub(super) fn scan_first_argument() -> *const c_char {
    super::early::get_fname().cast_const()
}

pub(super) unsafe fn scan_add_argument(name: *mut c_char, flag: c_int) {
    super::params::with_global_alist_mut(|alist| {
        // SAFETY: `alist` is `global_alist` and `name` is a valid NUL-terminated C string.
        unsafe { alist_add(ptr::from_mut(alist).cast(), name.cast(), flag) }
    });
}

pub(super) fn scan_swapcommand(command: &[u8]) {
    set_vim_var_string(VV_SWAPCOMMAND, Some(command));
}

pub(super) fn entry_missing_lua_arg(arg: Option<&CStr>) {
    diagnostics::print_mainerr(ERR_ARG_MISSING, arg, None);
}

pub(super) fn entry_stderr_text(message: &CStr) {
    use std::io::Write;
    let _ = std::io::stderr().write_all(message.to_bytes());
}

pub(super) fn entry_stdio_channel() -> bool {
    // SAFETY: Opens the stdio channel on the main thread with an initialized `CallbackReader`.
    unsafe {
        let mut error: *const u8 = ptr::null();
        crate::event::channel::retired::channel_from_stdio(true, callback_reader_init(), &mut error)
            != 0
    }
}

pub(super) fn entry_has_files() -> bool {
    !super::params::with_global_alist(|alist| alist.is_empty())
}

pub(super) fn entry_has_terminal() -> bool {
    reovim_base::editor_globals::stdin_isatty()
        || reovim_base::editor_globals::stdout_isatty()
        || stderr_isatty()
}

pub(super) fn entry_program_path() -> *const c_char {
    with_vim_var_cstr(VV_PROGPATH, |s| s.map_or(ptr::null(), CStr::as_ptr))
}

pub(super) fn entry_server_error() {
    // SAFETY: `IObuff` contains a NUL-terminated error message prepared by the caller.
    let msg = unsafe { CStr::from_ptr(globals_retired::IObuff.get().cast_const().cast()) };
    diagnostics::mainerr(msg, None, None);
}

pub(super) fn entry_unbuffer_stdout() {
    // SAFETY: Disabling buffering on `stdout` before output is valid on the main thread.
    unsafe {
        setbuf(stdout, ptr::null_mut());
    }
}

pub(super) fn entry_set_message_row() {
    let row = compute_message_row(
        crate::value::window::host::rows_val(),
        crate::value::window::host::command_height_val(),
    );
    // SAFETY: `cmdline_row` and `msg_row` are main-thread startup globals.
    unsafe {
        *globals_retired::cmdline_row.get().cast::<c_int>() = row;
        *globals_retired::msg_row.get().cast::<c_int>() = row;
    }
}

pub(super) fn entry_save_window_height() {
    if let Some(mut firstwin) = crate::value::window::host::firstwin_live_mut() {
        let height = firstwin.read(win::HEIGHT);
        firstwin.write(win::PREV_HEIGHT, height);
    }
}

pub(super) fn entry_open_script_output(path: &CStr, append: bool) -> bool {
    // SAFETY: `path` is a valid NUL-terminated path CStr; stores resulting `FILE*` in `scriptout`.
    unsafe {
        let fp = crate::filesystem::descriptors::reovim_os_fopen(
            path.as_ptr().cast(),
            script_output_open_mode(append).as_ptr().cast(),
        );
        *globals_retired::scriptout.get().cast::<*mut c_void>() = fp;
        !fp.is_null()
    }
}

pub(super) fn entry_script_output_error(path: &CStr) {
    write_stderr_parts(&[
        b"Cannot open for script output: \"",
        path.to_bytes(),
        b"\"\n",
    ]);
}

pub(super) fn entry_mark_init() {
    set_vim_var_number(VV_VIM_DID_INIT, 1);
}

pub(super) fn entry_list_swap_files() {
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
use crate::upcalls_l4_display::reovim_upcall_l4d_diff_win_options as diff_win_options;
fn set_vim_var_number(idx: c_int, val: i64) {
    // SAFETY: `idx` is a valid numeric vim variable index on the main thread.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr(idx, val) }
}
fn with_vim_var_cstr<R>(idx: c_int, f: impl FnOnce(Option<&CStr>) -> R) -> R {
    // SAFETY: `idx` is a valid string vim variable index; `v_get_str` returns a NUL-terminated pointer or NULL.
    let cstr = unsafe {
        let ptr = crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(idx);
        (!ptr.is_null()).then(|| CStr::from_ptr(ptr.cast()))
    };
    f(cstr)
}
fn apply_curbuf_autocmd(event: c_int) {
    let curbuf = crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| b.as_ptr());
    // SAFETY: `curbuf` is an initialized `buf_T*` (or NULL) on the main thread.
    unsafe {
        crate::autocmd::apply_autocmds(event, ptr::null(), ptr::null(), false, curbuf);
    }
}
fn set_vim_var_string(idx: c_int, val: Option<&[u8]>) {
    let (ptr, len) = match val {
        Some(bytes) => (bytes.as_ptr(), bytes.len() as isize),
        None => (ptr::null(), -1),
    };
    // SAFETY: `idx` is a valid vim variable index and `(ptr, len)` is either `(NULL, -1)` or a valid slice.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(idx, ptr, len) }
}
fn get_vim_var_list(idx: c_int) -> *mut c_void {
    // SAFETY: `idx` is a valid list vim variable index on the main thread.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_list(idx).cast() }
}
fn init_oldfiles_list() {
    // SAFETY: Allocates an empty vim list and assigns it to `v:oldfiles`.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_vim_var_list(
            VV_OLDFILES,
            crate::value::tv_list_alloc(0),
        )
    }
}
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later as redraw_later;

pub(super) fn entry_oldfiles_missing() -> bool {
    get_vim_var_list(VV_OLDFILES).is_null()
}

pub(super) fn entry_init_oldfiles() {
    init_oldfiles_list();
}

pub(super) fn entry_redraw_window() {
    let Some(curwin) = crate::value::window::host::curwin_live() else {
        return;
    };
    // SAFETY: `curwin` is a live `win_T*` on the main thread.
    unsafe {
        redraw_later(curwin.as_ptr(), UPD_VALID);
    }
}

pub(super) fn entry_clear_swap_command() {
    set_vim_var_string(VV_SWAPCOMMAND, None);
}

pub(super) fn entry_last_line() {
    if let (Some(curbuf), Some(mut curwin)) = (
        crate::value::window::host::curbuf_live(),
        crate::value::window::host::curwin_live_mut(),
    ) {
        let mut cursor = curwin.read(win::CURSOR);
        cursor.line = curbuf.read(buf::LINES);
        curwin.write(win::CURSOR, cursor);
    }
}

pub(super) fn entry_buf_enter() {
    apply_curbuf_autocmd(EVENT_BUFENTER);
}

pub(super) fn entry_first_error() {
    // SAFETY: Jumping to the first quickfix error with NULL `qi` uses the global quickfix list.
    unsafe {
        crate::upcalls_features::reovim_upcall_feat_qf_jump(ptr::null_mut(), 0, 0, 0);
    }
}

pub(super) fn entry_diff_first_window() {
    let Some(firstwin) = crate::value::window::host::firstwin_live() else {
        return;
    };
    // SAFETY: `firstwin` is a live `win_T*` on the main thread.
    unsafe {
        diff_win_options(firstwin.as_ptr(), false);
    }
}

pub(super) fn entry_redraw_all() {
    // SAFETY: Marking all windows for redraw on the main thread.
    unsafe {
        redraw_all_later(UPD_NOT_VALID);
    }
}

pub(super) fn entry_vim_enter() {
    set_vim_var_number(VV_VIM_DID_ENTER, 1);
    apply_curbuf_autocmd(EVENT_VIMENTER);
}

pub(super) fn entry_scrollbound_diff() -> bool {
    crate::value::window::host::curwin_live()
        .is_some_and(|w| w.read(win::DIFF) != 0 && w.read(win::SCROLLBIND) != 0)
}

pub(super) fn entry_stuff_nop() {
    // SAFETY: Stuffing `K_NOP` into the read buffer on the main thread.
    unsafe {
        stuffcharReadbuff(K_NOP);
    }
}

pub(super) fn entry_unnamed_clipboard() -> bool {
    // SAFETY: Reading `cb_flags` global on the main thread.
    unsafe {
        has_unnamed_clipboard_flag(*globals_retired::cb_flags.get().cast_const().cast::<u32>())
    }
}

// ============================================================================
// Startup entry points & exit helpers
// ============================================================================

pub(super) fn event_init() {
    reovim_event_init();
    startup_time_msg(c"event init");
}

pub(super) fn early_init(params: Option<&StartupParams>) {
    crate::key_trace::init();
    let clean = params.is_some_and(|p| p.clean);
    early::early_init(clean, argv0());
}

#[cfg(all(feature = "nvim-main", not(test)))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    // SAFETY: OS entry point passes valid `argc`/`argv` with `argv[0]` readable when non-null.
    unsafe {
        if !argv.is_null() && !(*argv).is_null() {
            let _ = ARGV0_STORAGE.set(CStr::from_ptr(*argv).to_owned());
        }
        let mut params = StartupParams::default();
        entry::main_entry(argc, argv, &mut params);
        startup_time_msg(c"before starting main loop");
        normal_enter(false, false);
        0
    }
}

pub(super) fn exit_process(r: c_int) -> ! {
    crate::key_trace::flush();
    let code = reovim_os_exit(r, event_teardown, reovim_exit_drain_output);
    std::process::exit(code)
}

pub unsafe extern "C" fn os_exit(r: c_int) -> ! {
    exit_process(r)
}

pub unsafe extern "C" fn getout(exitval: c_int) -> ! {
    #[cfg(debug_assertions)]
    {
        // SAFETY: Reading `ui_client_channel_id` on the main thread for debug invariant check.
        let channel_id = unsafe {
            *globals_retired::ui_client_channel_id
                .get()
                .cast_const()
                .cast::<u64>()
        };
        debug_assert_eq!(channel_id, 0);
    }
    let code = reovim_getout(exitval);
    exit_process(code)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn preserve_exit(errmsg: *const c_char) -> ! {
    // SAFETY: Caller passes a valid NUL-terminated error message (or NULL).
    unsafe { reovim_preserve_exit(errmsg) }
}

pub(crate) fn exit_set_status(status: c_int) {
    // SAFETY: `VV_EXITING` is a valid numeric vim variable index.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_type(VV_EXITING, VAR_NUMBER);
    }
    set_vim_var_number(VV_EXITING, i64::from(status));
}

pub(crate) fn exit_reason_empty() -> bool {
    with_vim_var_cstr(VV_EXITREASON, |s| s.is_none_or(CStr::is_empty))
}

pub(crate) fn exit_set_quit_reason() {
    set_vim_var_string(VV_EXITREASON, Some(b"quit"));
}

pub(crate) fn exit_buffer_has_swap(buf_ref: LiveBuffer<'_>) -> bool {
    buf_ref
        .read_linked::<MemfileTag>(buf::MEMFILE)
        .is_some_and(|mf| !mf.read(memfile::FNAME).is_null())
}

pub(crate) fn exit_buffer_event(buf_ref: LiveBuffer<'_>, unload: bool) -> bool {
    // SAFETY: `buf_ref` is a live `buf_T*`; `bufref` holds the 16-byte `bufref_T` struct.
    unsafe {
        let mut bufref = [0u64; 2];
        set_bufref(bufref.as_mut_ptr().cast(), buf_ref.as_ptr());
        let fname = buf_ref.read(buf::FNAME);
        crate::autocmd::apply_autocmds(
            exit_buffer_event_id(unload),
            fname,
            fname,
            false,
            buf_ref.as_ptr(),
        );
        bufref_valid(bufref.as_mut_ptr().cast())
    }
}

pub(crate) fn exit_vimleave(pre: bool) {
    apply_curbuf_autocmd(exit_vimleave_event_id(pre));
}

pub(crate) fn exit_shada_enabled() -> bool {
    // SAFETY: `p_shada` is a main-thread global string option pointer.
    unsafe {
        let p_shada = *globals_retired::p_shada
            .get()
            .cast_const()
            .cast::<*const c_char>();
        !p_shada.is_null() && *p_shada != 0
    }
}

pub(crate) fn exit_restore_title() {
    // SAFETY: `p_titleold` is a main-thread global string option pointer (NUL-terminated or NULL).
    unsafe {
        let p_titleold = *globals_retired::p_titleold
            .get()
            .cast_const()
            .cast::<*const c_char>();
        let title_cstr = (!p_titleold.is_null()).then(|| CStr::from_ptr(p_titleold));
        crate::upcalls_l6_ui::reovim_upcall_l6u_c_set_title(api_string_from_cstr(title_cstr));
    }
}

pub(crate) fn exit_stderr(message: &CStr) {
    use std::io::Write;
    let _ = std::io::stderr().write_all(message.to_bytes());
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
        let b_true = OptionArg::Bool(true).into_optval();
        assert_eq!(b_true.kind, OPT_VAL_BOOLEAN);

        let b_false = OptionArg::Bool(false).into_optval();
        assert_eq!(b_false.kind, OPT_VAL_BOOLEAN);

        let num = OptionArg::Number(42).into_optval();
        assert_eq!(num.kind, OPT_VAL_NUMBER);

        let text = OptionArg::Str(Some(c"NONE")).into_optval();
        assert_eq!(text.kind, OPT_VAL_STRING);

        let empty = OptionArg::Str(None).into_optval();
        assert_eq!(empty.kind, OPT_VAL_STRING);

        assert_eq!(
            scan_error_message(ScanError::Missing),
            Some(ERR_ARG_MISSING)
        );
        assert_eq!(
            scan_error_message(ScanError::EmbedConflict),
            Some(ERR_EMBED_CONFLICT)
        );
        assert_eq!(scan_error_message(ScanError::DuplicateScript), None);
    }

    #[test]
    fn format_cstr_parts_and_api_string_helpers() {
        assert_eq!(
            format_cstr_parts(&[b"E282: Cannot read from \"", b"init.lua", b"\""]).as_deref(),
            Some(c"E282: Cannot read from \"init.lua\"")
        );
        assert_eq!(format_cstr_parts(&[b"bad\0part"]), None);

        let empty = api_string_from_cstr(None);
        assert!(empty.data.is_null());
        assert_eq!(empty.size, 0);

        let title = api_string_from_cstr(Some(c"nvim"));
        assert!(!title.data.is_null());
        assert_eq!(title.size, 4);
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
