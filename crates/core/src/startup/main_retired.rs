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

// Verified C layout constants for macOS arm64 (neovim/src + build/reovim).
const LOOP_EVENTS_OFFSET: usize = 1072;
pub(super) const ALIST_ID_OFFSET: usize = 28;
pub(super) const AENTRY_SIZE: usize = 16;

pub(super) const TAB_TP_NEXT: usize = 8;
const TAB_TP_FIRSTWIN: usize = 40;

pub(super) const WIN_W_BUFFER: usize = 8;
pub(super) const WIN_W_NEXT: usize = 112;
const WIN_W_CURSOR_LNUM: usize = 136;
const WIN_W_HEIGHT: usize = 420;
const WIN_W_PREV_HEIGHT: usize = 428;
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
const BUF_CHANGEDTICK: usize = 224;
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
    unsafe { *argv0_storage.get() }
}

type OptVal = crate::options::OptionValue;
use crate::options::{OptionData as OptValData, OptionString as NvimString};

const _: () = assert!(core::mem::size_of::<CallbackReader>() == 64);

unsafe fn callback_reader_init() -> CallbackReader {
    // CALLBACK_READER_INIT has buffer = GA_EMPTY_INIT_VALUE (ga_itemsize = 1 at offset 36).
    let mut bytes = [0u8; 64];
    bytes[36] = 1;
    unsafe { core::mem::transmute(bytes) }
}

#[inline]
pub(super) unsafe fn c_stdout() -> *mut c_void {
    unsafe { stdout }
}

#[inline]
pub(super) unsafe fn c_stderr() -> *mut c_void {
    unsafe { stderr }
}

pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_os_isatty as os_isatty;
pub(super) fn diffopt_horizontal() -> bool {
    // SAFETY: Reading `diffopt_horizontal` flag has no preconditions.
    unsafe { crate::upcalls_l2::reovim_upcall_l2_diffopt_horizontal() }
}

pub(super) unsafe fn time_init(fname: *const c_char, proc_name: *const c_char) {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_time_init(fname.cast(), proc_name.cast()) }
}

pub(super) unsafe fn time_start(mesg: *const c_char) {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_time_start(mesg.cast()) }
}

pub(super) unsafe fn path_tail(fname: *const c_char) -> *mut c_char {
    unsafe { crate::paths::retired::entry_path_tail(fname.cast()).cast() }
}

pub(super) unsafe fn concat_fnames(
    fname1: *const c_char,
    fname2: *const c_char,
    sep: bool,
) -> *mut c_char {
    unsafe { crate::paths::retired::entry_concat_fnames(fname1.cast(), fname2.cast(), sep).cast() }
}

pub(super) unsafe fn path_fix_case(name: *mut c_char) {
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
    unsafe { crate::upcalls::reovim_lua_get_global().cast() }
}

#[inline]
unsafe fn optval_bool(value: bool) -> OptVal {
    OptVal {
        kind: OPT_VAL_BOOLEAN,
        data: OptValData {
            boolean: i32::from(value),
        },
    }
}

#[inline]
unsafe fn optval_number(value: i64) -> OptVal {
    OptVal {
        kind: OPT_VAL_NUMBER,
        data: OptValData { number: value },
    }
}

#[inline]
unsafe fn optval_cstr(value: *const c_char) -> OptVal {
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

pub(super) unsafe fn startup_time_msg(message: *const c_char) {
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
    unsafe { strcasecmp(left.cast(), right.cast()) }
}

pub(super) unsafe fn startup_config_dirs() -> *mut c_char {
    unsafe { crate::environment::stdpaths::entry_stdpaths_get_xdg_var(K_XDG_CONFIG_DIRS).cast() }
}

pub(super) unsafe fn startup_conflict(lua: *const c_char, vim: *const c_char) {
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
    unsafe {
        crate::message::semsg_fmt(
            ERR_CANNOT_READ.as_ptr().cast(),
            &[crate::message::FormatArg::Str(vimrc.cast())],
        );
    }
}

pub(super) unsafe fn startup_cursor() -> *mut c_int {
    unsafe {
        let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
        curwin.add(WIN_W_CURSOR_LNUM).cast()
    }
}

pub(super) unsafe fn startup_set_errorfile(name: *mut c_char) {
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
    unsafe {
        set_option_value_give_err(K_OPT_SHORTMESS, optval_cstr(value), 0);
    }
}

unsafe extern "C" fn event_teardown() -> bool {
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
    unsafe { strncasecmp(s.cast(), name.cast(), size) }
}

pub(super) unsafe fn scan_set_bool(option: c_int, value: bool) {
    unsafe {
        set_option_value_give_err(option, optval_bool(value), 0);
    }
}

pub(super) unsafe fn scan_set_string(option: c_int, value: *const c_char) {
    unsafe {
        set_option_value_give_err(option, optval_cstr(value), 0);
    }
}

pub(super) unsafe fn scan_set_height(height: c_int) {
    unsafe {
        set_option_value_give_err(K_OPT_WINDOW, optval_number(i64::from(height)), 0);
    }
}

pub(super) unsafe fn scan_binary() {
    unsafe {
        let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
        let bin_ptr = curbuf.add(BUF_B_P_BIN).cast::<c_int>();
        set_options_bin(*bin_ptr, 1, 0);
        *bin_ptr = 1;
    }
}

pub(super) unsafe fn scan_buffer_readonly() {
    unsafe {
        let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
        *curbuf.add(BUF_B_P_RO).cast::<c_int>() = 1;
    }
}

pub(super) unsafe fn scan_api_info() {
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
        let messages = [
            ERR_ARG_MISSING.as_ptr(),
            ERR_OPT_GARBAGE.as_ptr(),
            ERR_OPT_UNKNOWN.as_ptr(),
            ERR_TOO_MANY_ARGS.as_ptr(),
            ERR_EXTRA_CMD.as_ptr(),
            ERR_EMBED_CONFLICT.as_ptr(),
        ];
        diagnostics::mainerr(messages[kind as usize], opt, ptr::null())
    }
}

pub(super) unsafe fn scan_reserve_argument() {
    unsafe {
        crate::garray::ga_grow(globals_retired::global_alist.get().cast(), 1);
    }
}

pub(super) unsafe fn scan_first_argument() -> *const c_char {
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
    unsafe {
        alist_add(
            globals_retired::global_alist.get().cast(),
            name.cast(),
            flag,
        );
    }
}

pub(super) unsafe fn scan_swapcommand(command: *const c_char, len: isize) {
    unsafe {
        set_vim_var_string(VV_SWAPCOMMAND, command, len);
    }
}

pub(super) unsafe fn entry_equal_arg(a: *const c_char, b: *const c_char) -> bool {
    unsafe { strcasecmp(a.cast(), b.cast()) == 0 }
}

pub(super) unsafe fn entry_missing_lua_arg(arg: *mut c_char) {
    unsafe {
        diagnostics::print_mainerr(ERR_ARG_MISSING.as_ptr(), arg, ptr::null());
    }
}

pub(super) unsafe fn entry_stderr_text(message: *const c_char) {
    unsafe {
        fputs(message.cast(), c_stderr());
    }
}

pub(super) unsafe fn entry_stdio_channel() -> bool {
    unsafe {
        let mut error: *const u8 = ptr::null();
        crate::event::channel::retired::channel_from_stdio(true, callback_reader_init(), &mut error)
            != 0
    }
}

pub(super) unsafe fn entry_has_files() -> bool {
    unsafe {
        *(globals_retired::global_alist
            .get()
            .cast_const()
            .cast::<c_int>())
            > 0
    }
}

pub(super) unsafe fn entry_has_terminal() -> bool {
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
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(VV_PROGPATH).cast() }
}

pub(super) unsafe fn entry_server_error() {
    unsafe {
        diagnostics::mainerr(
            globals_retired::IObuff.get().cast_const().cast(),
            ptr::null(),
            ptr::null(),
        );
    }
}

pub(super) unsafe fn entry_unbuffer_stdout() {
    unsafe {
        setbuf(c_stdout(), ptr::null_mut());
    }
}

pub(super) unsafe fn entry_set_message_row() {
    unsafe {
        let rows = *globals_retired::Rows.get().cast_const().cast::<c_int>();
        let p_ch = *globals_retired::p_ch.get().cast_const().cast::<i64>();
        debug_assert!(
            p_ch >= 0 && i64::from(rows) >= p_ch && i64::from(rows) - p_ch <= i64::from(i32::MAX)
        );
        let row = rows - (p_ch as c_int);
        *globals_retired::cmdline_row.get().cast::<c_int>() = row;
        *globals_retired::msg_row.get().cast::<c_int>() = row;
    }
}

pub(super) unsafe fn entry_save_window_height() {
    unsafe {
        let firstwin = *globals_retired::firstwin
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let height = *firstwin.add(WIN_W_HEIGHT).cast::<c_int>();
        *firstwin.add(WIN_W_PREV_HEIGHT).cast::<c_int>() = height;
    }
}

pub(super) unsafe fn entry_open_script_output(path: *mut c_char, append: bool) -> bool {
    unsafe {
        let fp = crate::filesystem::descriptors::reovim_os_fopen(
            path.cast(),
            if append {
                c"ab".as_ptr().cast()
            } else {
                c"wb".as_ptr().cast()
            },
        );
        *globals_retired::scriptout.get().cast::<*mut c_void>() = fp;
        !fp.is_null()
    }
}

pub(super) unsafe fn entry_script_output_error(path: *mut c_char) {
    unsafe {
        fprintf(
            c_stderr(),
            c"Cannot open for script output: \"".as_ptr().cast(),
        );
        fprintf(c_stderr(), c"%s\"\n".as_ptr().cast(), path);
    }
}

pub(super) unsafe fn entry_mark_init() {
    unsafe {
        set_vim_var_nr(VV_VIM_DID_INIT, 1);
    }
}

pub(super) unsafe fn entry_list_swap_files() {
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
unsafe fn diff_win_options(wp: *mut c_void, addbuf: bool) {
    unsafe { crate::upcalls_l2::reovim_upcall_l2_diff_win_options(wp, addbuf) }
}
unsafe fn set_vim_var_nr(idx: c_int, val: i64) {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr(idx, val) }
}
unsafe fn set_vim_var_string(idx: c_int, val: *const c_char, len: isize) {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(idx, val.cast(), len) }
}
unsafe fn get_vim_var_list(idx: c_int) -> *mut c_void {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_list(idx).cast() }
}
unsafe fn init_oldfiles_list() {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_vim_var_list(
            VV_OLDFILES,
            crate::value::tv_list_alloc(0),
        )
    }
}
unsafe fn redraw_later(wp: *mut c_void, kind: c_int) {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(wp, kind) }
}

pub(super) unsafe fn entry_oldfiles_missing() -> bool {
    unsafe { get_vim_var_list(VV_OLDFILES).is_null() }
}

pub(super) unsafe fn entry_init_oldfiles() {
    unsafe {
        init_oldfiles_list();
    }
}

pub(super) unsafe fn entry_redraw_window() {
    unsafe {
        let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
        redraw_later(curwin.cast(), UPD_VALID);
    }
}

pub(super) unsafe fn entry_clear_swap_command() {
    unsafe {
        set_vim_var_string(VV_SWAPCOMMAND, ptr::null(), -1);
    }
}

pub(super) unsafe fn entry_last_line() {
    unsafe {
        let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
        let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
        let line_count = *curbuf.add(BUF_ML_LINE_COUNT).cast::<c_int>();
        *curwin.add(WIN_W_CURSOR_LNUM).cast::<c_int>() = line_count;
    }
}

pub(super) unsafe fn entry_buf_enter() {
    unsafe {
        let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
        crate::autocmd::apply_autocmds(
            EVENT_BUFENTER,
            ptr::null(),
            ptr::null(),
            false,
            curbuf.cast(),
        );
    }
}

pub(super) unsafe fn entry_first_error() {
    unsafe {
        crate::upcalls_l3::reovim_upcall_l3_qf_jump(ptr::null_mut(), 0, 0, 0);
    }
}

pub(super) unsafe fn entry_diff_first_window() {
    unsafe {
        let firstwin = *globals_retired::firstwin
            .get()
            .cast_const()
            .cast::<*mut u8>();
        diff_win_options(firstwin.cast(), false);
    }
}

pub(super) unsafe fn entry_diff_window_valid(window: *mut c_void) -> bool {
    unsafe {
        *window
            .cast::<u8>()
            .add(WIN_W_ARG_IDX_INVALID)
            .cast::<c_int>()
            == 0
    }
}

pub(super) unsafe fn entry_next_window(window: *mut c_void) -> *mut c_void {
    unsafe { *window.cast::<u8>().add(WIN_W_NEXT).cast::<*mut c_void>() }
}

pub(super) unsafe fn entry_redraw_all() {
    unsafe {
        redraw_all_later(UPD_NOT_VALID);
    }
}

pub(super) unsafe fn entry_vim_enter() {
    unsafe {
        set_vim_var_nr(VV_VIM_DID_ENTER, 1);
        let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
        crate::autocmd::apply_autocmds(
            EVENT_VIMENTER,
            ptr::null(),
            ptr::null(),
            false,
            curbuf.cast(),
        );
    }
}

pub(super) unsafe fn entry_scrollbound_diff() -> bool {
    unsafe {
        let curwin = *globals_retired::curwin.get().cast_const().cast::<*mut u8>();
        *curwin.add(WIN_W_P_DIFF).cast::<c_int>() != 0
            && *curwin.add(WIN_W_P_SCB).cast::<c_int>() != 0
    }
}

pub(super) unsafe fn entry_stuff_nop() {
    unsafe {
        stuffcharReadbuff(K_NOP);
    }
}

pub(super) unsafe fn entry_unnamed_clipboard() -> bool {
    unsafe {
        (*globals_retired::cb_flags.get().cast_const().cast::<u32>()
            & (K_OPT_CB_FLAG_UNNAMED | K_OPT_CB_FLAG_UNNAMEDPLUS))
            != 0
    }
}

// ============================================================================
// Exported C ABI functions (22/22 from neovim/src/nvim/main.c)
// ============================================================================

pub unsafe extern "C" fn event_init() {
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
    unsafe {
        crate::key_trace::init();
        early::early_init(!paramp.is_null() && (*paramp).clean, *argv0_storage.get());
    }
}

#[cfg(all(feature = "nvim-main", not(test)))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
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
    unsafe {
        crate::key_trace::flush();
        let code = reovim_os_exit(r, event_teardown, reovim_exit_drain_output);
        std::process::exit(code)
    }
}

pub unsafe extern "C" fn getout(exitval: c_int) -> ! {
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
    unsafe { reovim_preserve_exit(errmsg) }
}

pub unsafe extern "C" fn reovim_exit_set_status(status: c_int) {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_type(VV_EXITING, VAR_NUMBER);
        set_vim_var_nr(VV_EXITING, i64::from(status));
    }
}

pub unsafe extern "C" fn reovim_exit_reason_empty() -> bool {
    unsafe { *crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(VV_EXITREASON) == 0 }
}

pub unsafe extern "C" fn reovim_exit_set_quit_reason() {
    unsafe {
        set_vim_var_string(VV_EXITREASON, c"quit".as_ptr(), 4);
    }
}

pub unsafe extern "C" fn reovim_exit_next_tab(handle: *mut c_void) -> *mut c_void {
    unsafe { *handle.cast::<u8>().add(TAB_TP_NEXT).cast::<*mut c_void>() }
}

pub unsafe extern "C" fn reovim_exit_first_window(handle: *mut c_void) -> *mut c_void {
    unsafe {
        if handle
            == *globals_retired::curtab
                .get()
                .cast_const()
                .cast::<*mut c_void>()
        {
            (*globals_retired::firstwin
                .get()
                .cast_const()
                .cast::<*mut u8>())
            .cast()
        } else {
            *handle
                .cast::<u8>()
                .add(TAB_TP_FIRSTWIN)
                .cast::<*mut c_void>()
        }
    }
}

pub unsafe extern "C" fn reovim_exit_next_window(window: *mut c_void) -> *mut c_void {
    unsafe { *window.cast::<u8>().add(WIN_W_NEXT).cast::<*mut c_void>() }
}

pub unsafe extern "C" fn reovim_exit_window_buffer(window: *mut c_void) -> *mut c_void {
    unsafe { *window.cast::<u8>().add(WIN_W_BUFFER).cast::<*mut c_void>() }
}

pub unsafe extern "C" fn reovim_exit_next_buffer(buffer: *mut c_void) -> *mut c_void {
    unsafe { *buffer.cast::<u8>().add(BUF_B_NEXT).cast::<*mut c_void>() }
}

pub unsafe extern "C" fn reovim_exit_buffer_loaded(buffer: *mut c_void) -> bool {
    unsafe { !(*buffer.cast::<u8>().add(BUF_ML_MFP).cast::<*mut c_void>()).is_null() }
}

pub unsafe extern "C" fn reovim_exit_buffer_has_swap(buffer: *mut c_void) -> bool {
    unsafe {
        let mfp = *buffer.cast::<u8>().add(BUF_ML_MFP).cast::<*mut u8>();
        !mfp.is_null() && !(*mfp.add(MEMFILE_MF_FNAME).cast::<*mut c_char>()).is_null()
    }
}

pub unsafe extern "C" fn reovim_exit_changedtick(buffer: *mut c_void) -> i64 {
    unsafe { *buffer.cast::<u8>().add(BUF_CHANGEDTICK).cast::<i64>() }
}

pub unsafe extern "C" fn reovim_exit_buffer_event(buffer: *mut c_void, unload: bool) -> bool {
    unsafe {
        let mut bufref = [0u64; 2];
        set_bufref(bufref.as_mut_ptr().cast(), buffer);
        let fname = *buffer.cast::<u8>().add(BUF_B_FNAME).cast::<*mut c_char>();
        crate::autocmd::apply_autocmds(
            if unload {
                EVENT_BUFUNLOAD
            } else {
                EVENT_BUFWINLEAVE
            },
            fname.cast(),
            fname.cast(),
            false,
            buffer,
        );
        bufref_valid(bufref.as_mut_ptr().cast())
    }
}

pub unsafe extern "C" fn reovim_exit_vimleave(pre: bool) {
    unsafe {
        let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
        crate::autocmd::apply_autocmds(
            if pre {
                EVENT_VIMLEAVEPRE
            } else {
                EVENT_VIMLEAVE
            },
            ptr::null(),
            ptr::null(),
            false,
            curbuf.cast(),
        );
    }
}

pub unsafe extern "C" fn reovim_exit_shada_enabled() -> bool {
    unsafe {
        let p_shada = *globals_retired::p_shada
            .get()
            .cast_const()
            .cast::<*const c_char>();
        !p_shada.is_null() && *p_shada != 0
    }
}

pub unsafe extern "C" fn reovim_exit_restore_title() {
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
    unsafe {
        fputs(message.cast(), c_stderr());
    }
}
