//! Retired C entry point, process exit hooks, and startup host tables from `upstream/neovim/src/nvim/main.c`.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc,
    clashing_extern_declarations
)]
#![cfg_attr(
    any(test, not(feature = "nvim-main")),
    allow(dead_code, unused_imports)
)]

use super::params::StartupParams;
use core::ffi::{c_char, c_int, c_void};
use core::mem::MaybeUninit;
use core::ptr;

// Verified C layout constants for macOS arm64 (upstream/neovim/src + build/reovim).
const LOOP_EVENTS_OFFSET: usize = 1072;
const ALIST_ID_OFFSET: usize = 28;
const AENTRY_SIZE: usize = 16;

const TAB_TP_NEXT: usize = 8;
const TAB_TP_FIRSTWIN: usize = 40;

const WIN_W_BUFFER: usize = 8;
const WIN_W_NEXT: usize = 112;
const WIN_W_CURSOR_LNUM: usize = 136;
const WIN_W_HEIGHT: usize = 420;
const WIN_W_PREV_HEIGHT: usize = 428;
const WIN_W_ARG_IDX: usize = 784;
const WIN_W_ARG_IDX_INVALID: usize = 788;
const WIN_W_P_DIFF: usize = 824;
const WIN_W_P_FDL: usize = 872;
const WIN_W_P_PVW: usize = 996;
const WIN_W_P_SCB: usize = 1096;
const WIN_W_FLOATING: usize = 10417;

const BUF_HANDLE: usize = 0;
const BUF_ML_LINE_COUNT: usize = 8;
const BUF_ML_MFP: usize = 16;
const BUF_B_NEXT: usize = 120;
const BUF_B_FFNAME: usize = 160;
const BUF_B_FNAME: usize = 176;
const BUF_CHANGEDTICK: usize = 224;
const BUF_B_P_BIN: usize = 10136;
const BUF_B_P_RO: usize = 10616;

const MEMFILE_MF_FNAME: usize = 0;

const VV_PROGNAME: c_int = 27;
const VV_SWAPCOMMAND: c_int = 49;
const VV_OLDFILES: c_int = 58;
const VV_PROGPATH: c_int = 60;
const VV_VIM_DID_ENTER: c_int = 75;
const VV_ARGF: c_int = 88;
const VV_EXITING: c_int = 91;
const VV_VIM_DID_INIT: c_int = 94;
const VV_STARTTIME: c_int = 104;
const VV_EXITREASON: c_int = 105;

const VAR_NUMBER: c_int = 1;

const EVENT_BUFENTER: c_int = 3;
const EVENT_BUFUNLOAD: c_int = 15;
const EVENT_BUFWINLEAVE: c_int = 17;
const EVENT_VIMENTER: c_int = 132;
const EVENT_VIMLEAVE: c_int = 133;
const EVENT_VIMLEAVEPRE: c_int = 134;

const K_OPT_ARABIC: c_int = 3;
const K_OPT_ERRORFILE: c_int = 86;
const K_OPT_KEYMAP: c_int = 158;
const K_OPT_RIGHTLEFT: c_int = 238;
const K_OPT_SHADAFILE: c_int = 255;
const K_OPT_SHORTMESS: c_int = 267;
const K_OPT_VERBOSEFILE: c_int = 340;
const K_OPT_WINDOW: c_int = 358;

const K_XDG_CONFIG_DIRS: c_int = 5;
const K_EQUAL_FILES: c_int = 1;
const SID_CARG: c_int = -3;
const PATHSEP: u8 = b'/';
const MAXPATHL: usize = 4096;
const IOSIZE: usize = 1025;
const MAXLNUM: c_int = i32::MAX;
const EDIT_QF: c_int = 4;
const UPD_VALID: c_int = 10;
const UPD_NOT_VALID: c_int = 40;
const K_NOP: c_int = -25085;
const K_OPT_CB_FLAG_UNNAMED: u32 = 1;
const K_OPT_CB_FLAG_UNNAMEDPLUS: u32 = 2;
const LUA_GLOBALSINDEX: c_int = -10002;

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

static mut argv0: *mut c_char = ptr::null_mut();

#[repr(C)]
#[derive(Clone, Copy)]
struct NvimString {
    data: *mut c_char,
    size: usize,
}

#[repr(C)]
union OptValData {
    boolean: bool,
    number: i64,
    string: NvimString,
}

#[repr(C)]
struct OptVal {
    kind: c_int,
    data: OptValData,
}

#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct CallbackReader([u8; 64]);

const fn callback_reader_init() -> CallbackReader {
    // CALLBACK_READER_INIT has buffer = GA_EMPTY_INIT_VALUE (ga_itemsize = 1 at offset 36).
    let mut bytes = [0u8; 64];
    bytes[36] = 1;
    CallbackReader(bytes)
}

#[repr(C)]
struct ReovimUserConfig {
    config_dirs: unsafe extern "C" fn() -> *mut c_char,
    execute_env: unsafe extern "C" fn(*mut c_char) -> c_int,
    conflict: unsafe extern "C" fn(*const c_char, *const c_char),
    same_vimrc: unsafe extern "C" fn(*mut c_char) -> bool,
    exrc: *const c_int,
    separator: u8,
}

#[repr(C)]
struct ReovimCommands {
    context: *mut c_void,
    cursor: unsafe extern "C" fn() -> *mut c_int,
    depth: *const c_int,
    check_depth: unsafe extern "C" fn(c_int),
    timing: unsafe extern "C" fn(*const c_char),
    msg_scroll: *mut c_int,
    exmode: *const bool,
}

#[repr(C)]
struct ReovimEarly {
    starttime: c_int,
    args: *mut c_void,
    args_id: *mut c_int,
    path: unsafe extern "C" fn(*const c_char),
    windows_version: Option<unsafe extern "C" fn()>,
    timing: unsafe extern "C" fn(*const c_char),
}

#[repr(C)]
struct ReovimBufferFields {
    full_name: usize,
    next: usize,
    handle: usize,
}

#[repr(C)]
struct ReovimStartupRemote {
    out: *mut c_void,
    err: *mut c_void,
    redirect_error: Option<unsafe extern "C" fn()>,
    connect: unsafe extern "C" fn(*mut c_char, *mut *const c_char) -> u64,
}

#[repr(C)]
struct ReovimStartupWindows {
    args: *const c_void,
    arg_stride: usize,
    next_win: usize,
    win_buffer: usize,
    floating: usize,
    fold_level: usize,
    arg_index: usize,
    preview: usize,
    memfile: usize,
    full_name: usize,
    next_tab: usize,
    timing: unsafe extern "C" fn(*const c_char),
    set_shortmess: unsafe extern "C" fn(*mut c_char),
}

#[repr(C)]
struct ReovimScanHost {
    headless: *mut bool,
    embedded: *mut bool,
    exmode: *mut bool,
    silent: *mut bool,
    disable_preload: *mut bool,
    readonly: *mut bool,
    recovery: *mut bool,
    loadplugins: *mut c_int,
    write: *mut c_int,
    verbose: *mut i64,
    updatecount: *mut i64,
    shadafile: *const *mut c_char,
    arabic: c_int,
    rightleft: c_int,
    keymap: c_int,
    shada: c_int,
    verbosefile: c_int,
    set_bool: unsafe extern "C-unwind" fn(c_int, bool),
    set_string: unsafe extern "C-unwind" fn(c_int, *const c_char),
    set_height: unsafe extern "C-unwind" fn(c_int),
    set_binary: unsafe extern "C-unwind" fn(),
    set_buffer_readonly: unsafe extern "C" fn(),
    reset_modifiable: unsafe extern "C" fn(),
    usage: unsafe extern "C" fn(),
    version: unsafe extern "C" fn(),
    api_info: unsafe extern "C-unwind" fn(),
    exit: unsafe extern "C" fn(c_int) -> !,
    error: unsafe extern "C" fn(c_int, *const c_char, *const c_char) -> !,
    alloc: unsafe extern "C" fn(usize) -> *mut c_void,
    release: unsafe extern "C" fn(*mut c_void),
    reserve_argument: unsafe extern "C" fn(),
    first_argument: unsafe extern "C" fn() -> *const c_char,
    isdir: unsafe extern "C" fn(*const c_char) -> bool,
    path_tail: unsafe extern "C" fn(*const c_char) -> *mut c_char,
    concat: unsafe extern "C" fn(*const c_char, *const c_char, bool) -> *mut c_char,
    home: Option<unsafe extern "C" fn() -> *const c_char>,
    fix_case: Option<unsafe extern "C" fn(*mut c_char)>,
    edit_stdin: unsafe extern "C" fn(*mut StartupParams) -> bool,
    add_argument: unsafe extern "C-unwind" fn(*mut c_char, c_int),
    swapcommand: unsafe extern "C" fn(*const c_char, isize),
    time_msg: unsafe extern "C" fn(*const c_char),
    compare: unsafe extern "C" fn(*const c_char, *const c_char, usize) -> c_int,
}

#[repr(C)]
struct ReovimEntryHost {
    init_params: unsafe extern "C" fn(*mut StartupParams, c_int, *mut *mut c_char),
    init_startuptime: unsafe extern "C" fn(*mut StartupParams),
    check_and_set_isatty: unsafe extern "C" fn(*mut StartupParams),
    command_line_scan: unsafe extern "C" fn(*mut StartupParams),
    exe_pre_commands: unsafe extern "C" fn(*mut StartupParams),
    set_window_layout: unsafe extern "C" fn(*mut StartupParams),
    handle_quickfix: unsafe extern "C" fn(*mut StartupParams),
    create_windows: unsafe extern "C" fn(*mut StartupParams),
    edit_buffers: unsafe extern "C" fn(*mut StartupParams),
    exe_commands: unsafe extern "C" fn(*mut StartupParams),
    source_startup_scripts: unsafe extern "C" fn(*const StartupParams),
    get_fname: unsafe extern "C" fn(*mut StartupParams) -> *mut c_char,
    edit_stdin: unsafe extern "C" fn(*mut StartupParams) -> bool,
    remote_request:
        unsafe extern "C" fn(*mut StartupParams, c_int, *mut c_char, c_int, *mut *mut c_char, bool),
    handle_tag: unsafe extern "C" fn(*mut c_char),
    set_argf_var: unsafe extern "C" fn(),
    read_stdin: unsafe extern "C" fn(),
    equal_arg: unsafe extern "C" fn(*const c_char, *const c_char) -> bool,
    missing_lua_arg: unsafe extern "C" fn(*mut c_char),
    stderr_text: unsafe extern "C" fn(*const c_char),
    timing: unsafe extern "C" fn(*const c_char),
    save_stderr: unsafe extern "C" fn() -> c_int,
    close_stderr: unsafe extern "C" fn(c_int, bool),
    stdio_channel: unsafe extern "C" fn() -> bool,
    has_files: unsafe extern "C" fn() -> bool,
    has_terminal: unsafe extern "C" fn() -> bool,
    program_path: unsafe extern "C" fn() -> *const c_char,
    server_error: unsafe extern "C" fn(),
    unbuffer_stdout: unsafe extern "C" fn(),
    set_message_row: unsafe extern "C" fn(),
    save_window_height: unsafe extern "C" fn(),
    open_script_output: unsafe extern "C" fn(*mut c_char, bool) -> bool,
    script_output_error: unsafe extern "C" fn(*mut c_char),
    mark_init: unsafe extern "C" fn(),
    list_swap_files: unsafe extern "C" fn(),
    oldfiles_missing: unsafe extern "C" fn() -> bool,
    init_oldfiles: unsafe extern "C" fn(),
    redraw_window: unsafe extern "C" fn(),
    clear_swap_command: unsafe extern "C" fn(),
    last_line: unsafe extern "C" fn(),
    buf_enter: unsafe extern "C" fn(),
    first_error: unsafe extern "C" fn(),
    diff_first_window: unsafe extern "C" fn(),
    diff_window_valid: unsafe extern "C" fn(*mut c_void) -> bool,
    next_window: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    redraw_all: unsafe extern "C" fn(),
    vim_enter: unsafe extern "C" fn(),
    windows_title: unsafe extern "C" fn(bool),
    scrollbound_diff: unsafe extern "C" fn() -> bool,
    stuff_nop: unsafe extern "C" fn(),
    unnamed_clipboard: unsafe extern "C" fn() -> bool,
    log_lua: unsafe extern "C" fn(*const c_char),
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    static mut __stdoutp: *mut c_void;
    static mut __stderrp: *mut c_void;
}

#[cfg(not(target_os = "macos"))]
unsafe extern "C" {
    static mut stdout: *mut c_void;
    static mut stderr: *mut c_void;
}

#[inline]
unsafe fn c_stdout() -> *mut c_void {
    #[cfg(target_os = "macos")]
    unsafe {
        __stdoutp
    }
    #[cfg(not(target_os = "macos"))]
    unsafe {
        stdout
    }
}

#[inline]
unsafe fn c_stderr() -> *mut c_void {
    #[cfg(target_os = "macos")]
    unsafe {
        __stderrp
    }
    #[cfg(not(target_os = "macos"))]
    unsafe {
        stderr
    }
}

unsafe extern "C" {
    static mut main_loop: [u8; 1928];
    static mut resize_events: *mut c_void;
    static mut time_fd: *mut c_void;
    static mut global_alist: [u8; 32];
    static mut current_sctx: [u8; 32];
    static mut exestack: [u8; 24];
    static mut curwin: *mut u8;
    static mut firstwin: *mut u8;
    static mut curbuf: *mut u8;
    static mut curtab: *mut c_void;
    static mut msg_scroll: c_int;
    static mut exmode_active: bool;
    static mut headless_mode: bool;
    static mut embedded_mode: bool;
    static mut silent_mode: bool;
    static mut nlua_disable_preload: bool;
    static mut readonlymode: bool;
    static mut recoverymode: bool;
    static mut stdin_isatty: bool;
    static mut stdout_isatty: bool;
    static mut stderr_isatty: bool;
    static mut stdin_fd: c_int;
    static mut ui_client_channel_id: u64;
    static mut p_exrc: c_int;
    static mut p_lpl: c_int;
    static mut p_write: c_int;
    static mut p_verbose: i64;
    static mut p_uc: i64;
    static mut p_shadafile: *mut c_char;
    static mut p_shada: *const c_char;
    static mut p_titleold: *const c_char;
    static mut p_ch: i64;
    static mut Rows: c_int;
    static mut cmdline_row: c_int;
    static mut msg_row: c_int;
    static mut scriptout: *mut c_void;
    static mut cb_flags: u32;
    static mut info_message: bool;
    static mut msg_didout: bool;
    static mut IObuff: [c_char; IOSIZE];
    static mut NameBuff: [c_char; MAXPATHL];

    fn exit(code: c_int) -> !;
    fn fputs(s: *const c_char, stream: *mut c_void) -> c_int;
    fn fprintf(stream: *mut c_void, fmt: *const c_char, ...) -> c_int;
    fn setbuf(stream: *mut c_void, buf: *mut c_char);
    fn strcasecmp(a: *const c_char, b: *const c_char) -> c_int;
    fn strncasecmp(a: *const c_char, b: *const c_char, n: usize) -> c_int;
    fn tcdrain(fd: c_int) -> c_int;

    fn time_msg(mesg: *const c_char, start: *const c_void);
    fn time_init(fname: *const c_char, proc_name: *const c_char);
    fn time_start(mesg: *const c_char);
    fn normal_enter(cmdwin: bool, noexmode: bool);

    fn stdpaths_get_xdg_var(which: c_int) -> *mut c_char;
    fn semsg(fmt: *const c_char, ...) -> bool;
    fn path_full_compare(
        s1: *mut c_char,
        s2: *mut c_char,
        checkname: bool,
        expandenv: bool,
    ) -> c_int;
    fn set_option_direct(opt_idx: c_int, value: OptVal, opt_flags: c_int, set_sid: c_int);
    fn set_option_value_give_err(opt_idx: c_int, value: OptVal, opt_flags: c_int);
    fn set_options_bin(oldval: c_int, newval: c_int, opt_flags: c_int);
    fn reset_modifiable();
    fn api_metadata_raw() -> NvimString;
    fn os_write(fd: c_int, buf: *const c_char, size: usize, non_blocking: bool) -> isize;
    fn uv_strerror(err: c_int) -> *const c_char;
    fn vim_snprintf(dst: *mut c_char, size: usize, fmt: *const c_char, ...) -> c_int;
    fn xmalloc(size: usize) -> *mut c_void;
    fn xfree(ptr: *mut c_void);
    fn ga_grow(gap: *mut c_void, n: c_int);
    fn alist_name(entry: *mut u8) -> *mut c_char;
    fn alist_add(al: *mut c_void, fname: *mut c_char, set_fnum: c_int);
    fn os_isatty(fd: c_int) -> bool;
    fn os_fopen(path: *const c_char, flags: *const c_char) -> *mut c_void;
    fn path_tail(fname: *const c_char) -> *mut c_char;
    fn concat_fnames(fname1: *const c_char, fname2: *const c_char, sep: bool) -> *mut c_char;
    fn path_fix_case(name: *mut c_char);
    fn diffopt_horizontal() -> bool;
    fn channel_connect(
        tcp: bool,
        address: *const c_char,
        rpc: bool,
        on_output: CallbackReader,
        timeout: c_int,
        error: *mut *const c_char,
    ) -> u64;
    fn channel_from_stdio(rpc: bool, on_output: CallbackReader, error: *mut *const c_char) -> u64;
    fn get_global_lstate() -> *mut c_void;
    fn set_vim_var_type(idx: c_int, kind: c_int);
    fn get_vim_var_str(idx: c_int) -> *mut c_char;
    fn reovim_header_list_lock(list: *mut c_void, lock: c_int, debug: bool);
    fn recover_names(
        fname: *mut c_char,
        do_list: bool,
        ret_list: *mut c_void,
        nr: c_int,
        fname_out: *mut *mut c_char,
    ) -> c_int;
    fn redraw_all_later(kind: c_int);
    fn apply_autocmds(
        event: c_int,
        fname: *mut c_char,
        fname_io: *mut c_char,
        force: bool,
        buf: *mut c_void,
    ) -> bool;
    fn qf_jump(qi: *mut c_void, dir: c_int, errornr: c_int, forceit: bool);
    fn stuffcharReadbuff(c: c_int);
    fn set_bufref(bufref: *mut c_void, buf: *mut c_void);
    fn bufref_valid(bufref: *mut c_void) -> bool;
    fn cstr_as_string(s: *const c_char) -> NvimString;

    fn reovim_event_init(
        main_loop: *mut c_void,
        events: *const *mut c_void,
        resize_events: *mut *mut c_void,
    );
    fn reovim_event_teardown(main_loop: *mut c_void, events: *mut c_void) -> bool;
    fn reovim_os_exit(
        status: c_int,
        teardown: unsafe extern "C" fn() -> bool,
        drain_output: unsafe extern "C" fn(),
    ) -> c_int;
    fn reovim_getout(exitval: c_int) -> c_int;
    fn reovim_preserve_exit(errmsg: *const c_char) -> !;
    fn reovim_main_entry(
        argc: c_int,
        argv: *mut *mut c_char,
        params: *mut StartupParams,
        caller: *const c_char,
        host: *const ReovimEntryHost,
    );
    fn reovim_early_init(clean: bool, argv0: *const c_char, host: *const ReovimEarly);
    fn reovim_init_path(
        exename: *const c_char,
        path: *mut c_char,
        capacity: usize,
        progpath: c_int,
        progname: c_int,
        append: Option<unsafe extern "C" fn(*const c_char) -> bool>,
    );
    fn reovim_init_params(params: *mut StartupParams, argc: c_int, argv: *mut *mut c_char);
    fn reovim_init_startuptime(
        argc: c_int,
        argv: *const *const c_char,
        compare: unsafe extern "C" fn(*const c_char, *const c_char) -> c_int,
        init: unsafe extern "C" fn(*const c_char, *const c_char),
        start: unsafe extern "C" fn(*const c_char),
    );
    fn reovim_check_and_set_isatty(
        stdin: *mut bool,
        stdout: *mut bool,
        stderr: *mut bool,
        isatty: unsafe extern "C" fn(c_int) -> bool,
        time_msg: unsafe extern "C" fn(*const c_char),
    );
    fn reovim_command_line_scan(params: *mut StartupParams, host: *const ReovimScanHost);
    fn reovim_set_argf_var(
        args: *const c_void,
        stride: usize,
        namebuf: *mut c_char,
        size: usize,
        index: c_int,
        lock: unsafe extern "C" fn(*mut c_void, c_int),
    );
    fn reovim_get_fname(args: *const c_void) -> *mut c_char;
    fn reovim_edit_stdin(
        explicit: bool,
        headless: bool,
        embedded: bool,
        fd: c_int,
        exmode: bool,
        text: bool,
        tty: bool,
        edit_type: c_int,
        scriptin: *const c_char,
    ) -> bool;
    fn reovim_set_window_layout(
        diff: bool,
        layout: c_int,
        horizontal: unsafe extern "C" fn() -> bool,
    ) -> c_int;
    fn reovim_handle_quickfix(
        edit_type: c_int,
        file: *mut c_char,
        io: *mut c_char,
        size: usize,
        set_file: unsafe extern "C" fn(*mut c_char),
        timing: unsafe extern "C" fn(*const c_char),
    );
    fn reovim_handle_tag(
        tag: *const c_char,
        io: *mut c_char,
        size: usize,
        timing: unsafe extern "C" fn(*const c_char),
    );
    fn reovim_read_stdin(
        fields: *const ReovimBufferFields,
        maxline: c_int,
        timing: unsafe extern "C" fn(*const c_char),
    );
    fn reovim_create_windows(params: *mut StartupParams, host: *const ReovimStartupWindows);
    fn reovim_edit_buffers(params: *const StartupParams, host: *const ReovimStartupWindows);
    fn reovim_exe_pre_commands(
        cmds: *const *const c_char,
        count: c_int,
        label: *const c_char,
        host: *const ReovimCommands,
    );
    fn reovim_exe_commands(
        cmds: *const *mut c_char,
        to_free: *const c_char,
        count: c_int,
        tagname: *const c_char,
        quickfix: bool,
        host: *const ReovimCommands,
    );
    fn reovim_execute_env(env: *const c_char, host: *const ReovimCommands) -> c_int;
    fn reovim_do_system_initialization(dirs: *mut c_char, separator: u8, fallback: *const c_char);
    fn reovim_do_user_initialization(host: *const ReovimUserConfig) -> bool;
    fn reovim_do_exrc_initialization(state: *mut c_void, globals: c_int, stderr: *mut c_void);
    fn reovim_source_startup_scripts(
        vimrc: *const c_char,
        silent: bool,
        system: unsafe extern "C" fn(),
        user: unsafe extern "C" fn() -> bool,
        exrc: unsafe extern "C" fn(),
        unreadable: unsafe extern "C" fn(*const c_char),
        timing: unsafe extern "C" fn(*const c_char),
    );
    fn reovim_server_connect(
        address: *mut c_char,
        errmsg: *mut *const c_char,
        connect: unsafe extern "C" fn(bool, *mut c_char, bool, c_int, *mut *const c_char) -> u64,
    ) -> u64;
    fn reovim_remote_request(
        params: *mut StartupParams,
        index: c_int,
        address: *mut c_char,
        argc: c_int,
        argv: *mut *mut c_char,
        ui_only: bool,
        host: *const ReovimStartupRemote,
    );
    fn reovim_print_mainerr(
        argv0: *const c_char,
        msg: *const c_char,
        arg: *const c_char,
        detail: *const c_char,
        stderr: *mut c_void,
        translate: unsafe extern "C" fn(*const c_char) -> *const c_char,
    );
    fn reovim_mainerr(
        msg: *const c_char,
        arg: *const c_char,
        detail: *const c_char,
        print: unsafe extern "C" fn(*const c_char, *const c_char, *const c_char),
    ) -> !;
    fn reovim_version(info: *mut bool, didout: *mut bool);
    fn reovim_usage(
        stdout: *mut c_void,
        translate: unsafe extern "C" fn(*const c_char) -> *const c_char,
    );
}

#[inline]
unsafe fn optval_bool(value: bool) -> OptVal {
    OptVal {
        kind: OPT_VAL_BOOLEAN,
        data: OptValData { boolean: value },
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
    OptVal {
        kind: OPT_VAL_STRING,
        data: OptValData {
            string: unsafe { cstr_as_string(value) },
        },
    }
}

unsafe extern "C" fn reovim_startup_time_msg(message: *const c_char) {
    unsafe {
        if !time_fd.is_null() {
            time_msg(message, ptr::null());
        }
    }
}

unsafe extern "C" fn reovim_startup_stricmp(left: *const c_char, right: *const c_char) -> c_int {
    unsafe { strcasecmp(left, right) }
}

unsafe extern "C" fn reovim_startup_translate(text: *const c_char) -> *const c_char {
    text
}

unsafe extern "C" fn reovim_startup_config_dirs() -> *mut c_char {
    unsafe { stdpaths_get_xdg_var(K_XDG_CONFIG_DIRS) }
}

unsafe extern "C" fn reovim_startup_conflict(lua: *const c_char, vim: *const c_char) {
    unsafe {
        semsg(ERR_CONFLICTING_CONFIGS.as_ptr(), lua, vim);
    }
}

unsafe extern "C" fn reovim_startup_same_vimrc(path: *mut c_char) -> bool {
    unsafe { path_full_compare(c".nvimrc".as_ptr().cast_mut(), path, false, true) == K_EQUAL_FILES }
}

unsafe extern "C" fn reovim_startup_unreadable(vimrc: *const c_char) {
    unsafe {
        semsg(ERR_CANNOT_READ.as_ptr(), vimrc);
    }
}

unsafe extern "C" fn reovim_startup_cursor() -> *mut c_int {
    unsafe { curwin.add(WIN_W_CURSOR_LNUM).cast() }
}

unsafe extern "C" fn reovim_startup_check_depth(_depth: c_int) {}

unsafe fn startup_commands_host() -> ReovimCommands {
    ReovimCommands {
        context: (&raw mut current_sctx).cast(),
        cursor: reovim_startup_cursor,
        depth: (&raw const exestack).cast(),
        check_depth: reovim_startup_check_depth,
        timing: reovim_startup_time_msg,
        msg_scroll: &raw mut msg_scroll,
        exmode: &raw const exmode_active,
    }
}

unsafe extern "C" fn init_path(exename: *const c_char) {
    unsafe {
        let mut exepath = [0 as c_char; MAXPATHL];
        reovim_init_path(
            exename,
            exepath.as_mut_ptr(),
            exepath.len(),
            VV_PROGPATH,
            VV_PROGNAME,
            None,
        );
    }
}

unsafe extern "C" fn reovim_startup_set_errorfile(name: *mut c_char) {
    unsafe {
        set_option_direct(K_OPT_ERRORFILE, optval_cstr(name), 0, SID_CARG);
    }
}

static REOVIM_STARTUP_BUFFER_FIELDS: ReovimBufferFields = ReovimBufferFields {
    full_name: BUF_B_FFNAME,
    next: BUF_B_NEXT,
    handle: BUF_HANDLE,
};

unsafe extern "C" fn reovim_startup_connect(
    tcp: bool,
    address: *mut c_char,
    rpc: bool,
    timeout: c_int,
    error: *mut *const c_char,
) -> u64 {
    unsafe { channel_connect(tcp, address, rpc, callback_reader_init(), timeout, error) }
}

unsafe extern "C" fn server_connect(server_addr: *mut c_char, errmsg: *mut *const c_char) -> u64 {
    unsafe { reovim_server_connect(server_addr, errmsg, reovim_startup_connect) }
}

unsafe extern "C" fn reovim_startup_set_shortmess(value: *mut c_char) {
    unsafe {
        set_option_value_give_err(K_OPT_SHORTMESS, optval_cstr(value), 0);
    }
}

unsafe fn startup_windows_host() -> ReovimStartupWindows {
    ReovimStartupWindows {
        args: (&raw const global_alist).cast(),
        arg_stride: AENTRY_SIZE,
        next_win: WIN_W_NEXT,
        win_buffer: WIN_W_BUFFER,
        floating: WIN_W_FLOATING,
        fold_level: WIN_W_P_FDL,
        arg_index: WIN_W_ARG_IDX,
        preview: WIN_W_P_PVW,
        memfile: BUF_ML_MFP,
        full_name: BUF_B_FFNAME,
        next_tab: TAB_TP_NEXT,
        timing: reovim_startup_time_msg,
        set_shortmess: reovim_startup_set_shortmess,
    }
}

unsafe extern "C" fn event_teardown() -> bool {
    unsafe {
        let events = *((&raw const main_loop)
            .cast::<u8>()
            .add(LOOP_EVENTS_OFFSET)
            .cast::<*mut c_void>());
        reovim_event_teardown((&raw mut main_loop).cast(), events)
    }
}

unsafe extern "C" fn reovim_exit_drain_output() {
    unsafe {
        if stdout_isatty {
            tcdrain(1);
        }
        if stderr_isatty {
            tcdrain(2);
        }
    }
}

unsafe extern "C" fn print_mainerr(msg1: *const c_char, msg2: *const c_char, msg3: *const c_char) {
    unsafe {
        reovim_print_mainerr(
            argv0,
            msg1,
            msg2,
            msg3,
            c_stderr(),
            reovim_startup_translate,
        );
    }
}

unsafe extern "C" fn mainerr(msg1: *const c_char, msg2: *const c_char, msg3: *const c_char) -> ! {
    unsafe { reovim_mainerr(msg1, msg2, msg3, print_mainerr) }
}

unsafe extern "C" fn version() {
    unsafe {
        reovim_version(&raw mut info_message, &raw mut msg_didout);
    }
}

unsafe extern "C" fn usage() {
    unsafe {
        reovim_usage(c_stdout(), reovim_startup_translate);
    }
}

unsafe extern "C" fn reovim_scan_compare(
    s: *const c_char,
    name: *const c_char,
    size: usize,
) -> c_int {
    unsafe { strncasecmp(s, name, size) }
}

unsafe extern "C-unwind" fn reovim_scan_set_bool(option: c_int, value: bool) {
    unsafe {
        set_option_value_give_err(option, optval_bool(value), 0);
    }
}

unsafe extern "C-unwind" fn reovim_scan_set_string(option: c_int, value: *const c_char) {
    unsafe {
        set_option_value_give_err(option, optval_cstr(value), 0);
    }
}

unsafe extern "C-unwind" fn reovim_scan_set_height(height: c_int) {
    unsafe {
        set_option_value_give_err(K_OPT_WINDOW, optval_number(i64::from(height)), 0);
    }
}

unsafe extern "C-unwind" fn reovim_scan_binary() {
    unsafe {
        let bin_ptr = curbuf.add(BUF_B_P_BIN).cast::<c_int>();
        set_options_bin(*bin_ptr, 1, 0);
        *bin_ptr = 1;
    }
}

unsafe extern "C" fn reovim_scan_buffer_readonly() {
    unsafe {
        *curbuf.add(BUF_B_P_RO).cast::<c_int>() = 1;
    }
}

unsafe extern "C-unwind" fn reovim_scan_api_info() {
    unsafe {
        let data = api_metadata_raw();
        let written = os_write(1, data.data, data.size, false);
        if written < 0 {
            semsg(
                c"E5420: Failed to write to file: %s".as_ptr(),
                uv_strerror(written as c_int),
            );
        }
    }
}

unsafe extern "C" fn reovim_scan_error(kind: c_int, opt: *const c_char, arg: *const c_char) -> ! {
    unsafe {
        if kind == 6 {
            vim_snprintf(
                (&raw mut IObuff).cast(),
                IOSIZE,
                c"Attempt to open script file again: \"%s %s\"\n".as_ptr(),
                opt,
                arg,
            );
            fprintf(
                c_stderr(),
                c"%s".as_ptr(),
                (&raw const IObuff).cast::<c_char>(),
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
        mainerr(messages[kind as usize], opt, ptr::null())
    }
}

unsafe extern "C" fn reovim_scan_reserve_argument() {
    unsafe {
        ga_grow((&raw mut global_alist).cast(), 1);
    }
}

unsafe extern "C" fn reovim_scan_first_argument() -> *const c_char {
    unsafe {
        let len = *((&raw const global_alist).cast::<c_int>());
        if len > 0 {
            let data = *((&raw const global_alist)
                .cast::<u8>()
                .add(16)
                .cast::<*mut u8>());
            alist_name(data)
        } else {
            ptr::null()
        }
    }
}

unsafe extern "C-unwind" fn reovim_scan_add_argument(name: *mut c_char, flag: c_int) {
    unsafe {
        alist_add((&raw mut global_alist).cast(), name, flag);
    }
}

unsafe extern "C" fn reovim_scan_swapcommand(command: *const c_char, len: isize) {
    unsafe {
        set_vim_var_string(VV_SWAPCOMMAND, command, len);
    }
}

unsafe extern "C" fn edit_stdin_cb(parmp: *mut StartupParams) -> bool {
    unsafe {
        let p = &*parmp;
        reovim_edit_stdin(
            p.had_stdin_file,
            headless_mode,
            embedded_mode,
            stdin_fd,
            exmode_active,
            p.input_istext,
            stdin_isatty,
            p.edit_type,
            p.scriptin,
        )
    }
}

unsafe extern "C" fn command_line_scan_cb(parmp: *mut StartupParams) {
    unsafe {
        let host = ReovimScanHost {
            headless: &raw mut headless_mode,
            embedded: &raw mut embedded_mode,
            exmode: &raw mut exmode_active,
            silent: &raw mut silent_mode,
            disable_preload: &raw mut nlua_disable_preload,
            readonly: &raw mut readonlymode,
            recovery: &raw mut recoverymode,
            loadplugins: &raw mut p_lpl,
            write: &raw mut p_write,
            verbose: &raw mut p_verbose,
            updatecount: &raw mut p_uc,
            shadafile: &raw const p_shadafile,
            arabic: K_OPT_ARABIC,
            rightleft: K_OPT_RIGHTLEFT,
            keymap: K_OPT_KEYMAP,
            shada: K_OPT_SHADAFILE,
            verbosefile: K_OPT_VERBOSEFILE,
            set_bool: reovim_scan_set_bool,
            set_string: reovim_scan_set_string,
            set_height: reovim_scan_set_height,
            set_binary: reovim_scan_binary,
            set_buffer_readonly: reovim_scan_buffer_readonly,
            reset_modifiable,
            usage,
            version,
            api_info: reovim_scan_api_info,
            exit: os_exit,
            error: reovim_scan_error,
            alloc: xmalloc,
            release: xfree,
            reserve_argument: reovim_scan_reserve_argument,
            first_argument: reovim_scan_first_argument,
            isdir: os_isdir,
            path_tail,
            concat: concat_fnames,
            home: None,
            fix_case: Some(path_fix_case),
            edit_stdin: edit_stdin_cb,
            add_argument: reovim_scan_add_argument,
            swapcommand: reovim_scan_swapcommand,
            time_msg: reovim_startup_time_msg,
            compare: reovim_scan_compare,
        };
        reovim_command_line_scan(parmp, &host);
    }
}

unsafe extern "C" fn tv_list_set_lock_cb(list: *mut c_void, lock: c_int) {
    unsafe {
        reovim_header_list_lock(list, lock, false);
    }
}

unsafe extern "C" fn set_argf_var_cb() {
    unsafe {
        reovim_set_argf_var(
            (&raw const global_alist).cast(),
            AENTRY_SIZE,
            (&raw mut NameBuff).cast(),
            MAXPATHL,
            VV_ARGF,
            tv_list_set_lock_cb,
        );
    }
}

unsafe extern "C" fn init_params_cb(
    parmp: *mut StartupParams,
    argc: c_int,
    argv: *mut *mut c_char,
) {
    unsafe {
        reovim_init_params(parmp, argc, argv);
    }
}

unsafe extern "C" fn init_startuptime_cb(parmp: *mut StartupParams) {
    unsafe {
        reovim_init_startuptime(
            (*parmp).argc,
            (*parmp).argv.cast(),
            reovim_startup_stricmp,
            time_init,
            time_start,
        );
    }
}

unsafe extern "C" fn check_and_set_isatty_cb(_parmp: *mut StartupParams) {
    unsafe {
        reovim_check_and_set_isatty(
            &raw mut stdin_isatty,
            &raw mut stdout_isatty,
            &raw mut stderr_isatty,
            os_isatty,
            reovim_startup_time_msg,
        );
    }
}

unsafe extern "C" fn get_fname_cb(_parmp: *mut StartupParams) -> *mut c_char {
    unsafe { reovim_get_fname((&raw const global_alist).cast()) }
}

unsafe extern "C" fn set_window_layout_cb(parmp: *mut StartupParams) {
    unsafe {
        (*parmp).window_layout = reovim_set_window_layout(
            (*parmp).diff_mode != 0,
            (*parmp).window_layout,
            diffopt_horizontal,
        );
    }
}

unsafe extern "C" fn handle_quickfix_cb(parmp: *mut StartupParams) {
    unsafe {
        reovim_handle_quickfix(
            (*parmp).edit_type,
            (*parmp).use_ef,
            (&raw mut IObuff).cast(),
            IOSIZE,
            reovim_startup_set_errorfile,
            reovim_startup_time_msg,
        );
    }
}

unsafe extern "C" fn handle_tag_cb(tagname: *mut c_char) {
    unsafe {
        reovim_handle_tag(
            tagname,
            (&raw mut IObuff).cast(),
            IOSIZE,
            reovim_startup_time_msg,
        );
    }
}

unsafe extern "C" fn read_stdin_cb() {
    unsafe {
        reovim_read_stdin(
            &raw const REOVIM_STARTUP_BUFFER_FIELDS,
            MAXLNUM,
            reovim_startup_time_msg,
        );
    }
}

unsafe extern "C" fn create_windows_cb(parmp: *mut StartupParams) {
    unsafe {
        let host = startup_windows_host();
        reovim_create_windows(parmp, &host);
    }
}

unsafe extern "C" fn edit_buffers_cb(parmp: *mut StartupParams) {
    unsafe {
        let host = startup_windows_host();
        reovim_edit_buffers(parmp, &host);
    }
}

unsafe extern "C" fn exe_pre_commands_cb(parmp: *mut StartupParams) {
    unsafe {
        let host = startup_commands_host();
        reovim_exe_pre_commands(
            (*parmp).pre_commands.as_ptr().cast(),
            (*parmp).n_pre_commands,
            c"pre-vimrc command line".as_ptr(),
            &host,
        );
    }
}

unsafe extern "C" fn exe_commands_cb(parmp: *mut StartupParams) {
    unsafe {
        let host = startup_commands_host();
        reovim_exe_commands(
            (*parmp).commands.as_ptr(),
            (*parmp).cmds_tofree.as_ptr(),
            (*parmp).n_commands,
            (*parmp).tagname,
            (*parmp).edit_type == EDIT_QF,
            &host,
        );
    }
}

unsafe extern "C" fn execute_env_cb(env: *mut c_char) -> c_int {
    unsafe {
        let host = startup_commands_host();
        reovim_execute_env(env, &host)
    }
}

unsafe extern "C" fn do_system_initialization_cb() {
    unsafe {
        reovim_do_system_initialization(
            reovim_startup_config_dirs(),
            PATHSEP,
            c"$VIM/sysinit.vim".as_ptr(),
        );
    }
}

unsafe extern "C" fn do_user_initialization_cb() -> bool {
    unsafe {
        let host = ReovimUserConfig {
            config_dirs: reovim_startup_config_dirs,
            execute_env: execute_env_cb,
            conflict: reovim_startup_conflict,
            same_vimrc: reovim_startup_same_vimrc,
            exrc: &raw const p_exrc,
            separator: PATHSEP,
        };
        reovim_do_user_initialization(&host)
    }
}

unsafe extern "C" fn do_exrc_initialization_cb() {
    unsafe {
        let state = get_global_lstate();
        debug_assert!(!state.is_null());
        reovim_do_exrc_initialization(state, LUA_GLOBALSINDEX, c_stderr());
    }
}

unsafe extern "C" fn source_startup_scripts_cb(parmp: *const StartupParams) {
    unsafe {
        reovim_source_startup_scripts(
            (*parmp).use_vimrc,
            silent_mode,
            do_system_initialization_cb,
            do_user_initialization_cb,
            do_exrc_initialization_cb,
            reovim_startup_unreadable,
            reovim_startup_time_msg,
        );
    }
}

unsafe extern "C" fn remote_request_cb(
    params: *mut StartupParams,
    remote_args: c_int,
    server_addr: *mut c_char,
    argc: c_int,
    argv: *mut *mut c_char,
    ui_only: bool,
) {
    unsafe {
        let io = ReovimStartupRemote {
            out: c_stdout(),
            err: c_stderr(),
            redirect_error: None,
            connect: server_connect,
        };
        reovim_remote_request(params, remote_args, server_addr, argc, argv, ui_only, &io);
    }
}

unsafe extern "C" fn reovim_entry_equal_arg(a: *const c_char, b: *const c_char) -> bool {
    unsafe { strcasecmp(a, b) == 0 }
}

unsafe extern "C" fn reovim_entry_missing_lua_arg(arg: *mut c_char) {
    unsafe {
        print_mainerr(ERR_ARG_MISSING.as_ptr(), arg, ptr::null());
    }
}

unsafe extern "C" fn reovim_entry_stderr_text(message: *const c_char) {
    unsafe {
        fputs(message, c_stderr());
    }
}

unsafe extern "C" fn reovim_entry_save_stderr() -> c_int {
    -1
}

unsafe extern "C" fn reovim_entry_close_stderr(_saved: c_int, _restore: bool) {}

unsafe extern "C" fn reovim_entry_stdio_channel() -> bool {
    unsafe {
        let mut error: *const c_char = ptr::null();
        channel_from_stdio(true, callback_reader_init(), &mut error) != 0
    }
}

unsafe extern "C" fn reovim_entry_has_files() -> bool {
    unsafe { *((&raw const global_alist).cast::<c_int>()) > 0 }
}

unsafe extern "C" fn reovim_entry_has_terminal() -> bool {
    unsafe { stdin_isatty || stdout_isatty || stderr_isatty }
}

unsafe extern "C" fn reovim_entry_program_path() -> *const c_char {
    unsafe { get_vim_var_str(VV_PROGPATH) }
}

unsafe extern "C" fn reovim_entry_server_error() {
    unsafe {
        mainerr((&raw const IObuff).cast(), ptr::null(), ptr::null());
    }
}

unsafe extern "C" fn reovim_entry_unbuffer_stdout() {
    unsafe {
        setbuf(c_stdout(), ptr::null_mut());
    }
}

unsafe extern "C" fn reovim_entry_set_message_row() {
    unsafe {
        debug_assert!(
            p_ch >= 0 && i64::from(Rows) >= p_ch && i64::from(Rows) - p_ch <= i64::from(i32::MAX)
        );
        cmdline_row = Rows - (p_ch as c_int);
        msg_row = cmdline_row;
    }
}

unsafe extern "C" fn reovim_entry_save_window_height() {
    unsafe {
        let height = *firstwin.add(WIN_W_HEIGHT).cast::<c_int>();
        *firstwin.add(WIN_W_PREV_HEIGHT).cast::<c_int>() = height;
    }
}

unsafe extern "C" fn reovim_entry_open_script_output(path: *mut c_char, append: bool) -> bool {
    unsafe {
        scriptout = os_fopen(
            path,
            if append {
                c"ab".as_ptr()
            } else {
                c"wb".as_ptr()
            },
        );
        !scriptout.is_null()
    }
}

unsafe extern "C" fn reovim_entry_script_output_error(path: *mut c_char) {
    unsafe {
        fprintf(c_stderr(), c"Cannot open for script output: \"".as_ptr());
        fprintf(c_stderr(), c"%s\"\n".as_ptr(), path);
    }
}

unsafe extern "C" fn reovim_entry_mark_init() {
    unsafe {
        set_vim_var_nr(VV_VIM_DID_INIT, 1);
    }
}

unsafe extern "C" fn reovim_entry_list_swap_files() {
    unsafe {
        recover_names(ptr::null_mut(), true, ptr::null_mut(), 0, ptr::null_mut());
    }
}

// Direct Rust owners for helpers retired from the C side.
unsafe extern "C" fn os_isdir(name: *const c_char) -> bool {
    unsafe { crate::filesystem::os_isdir(name.cast()) }
}
unsafe fn diff_win_options(wp: *mut c_void, addbuf: bool) {
    unsafe { crate::diff::windows::diff_win_options(wp, addbuf) }
}
unsafe fn set_vim_var_nr(idx: c_int, val: i64) {
    unsafe { crate::value::expression::evaluator::vars::set_vim_var_nr(idx, val) }
}
unsafe fn set_vim_var_string(idx: c_int, val: *const c_char, len: isize) {
    unsafe { crate::value::expression::evaluator::direct::set_vim_var_string(idx, val.cast(), len) }
}
unsafe fn get_vim_var_list(idx: c_int) -> *mut c_void {
    unsafe { crate::value::expression::evaluator::vars::get_vim_var_list(idx).cast() }
}
unsafe fn init_oldfiles_list() {
    unsafe {
        crate::value::expression::evaluator::direct::set_vim_var_list(
            VV_OLDFILES,
            crate::value::tv_list_alloc(0),
        )
    }
}
unsafe fn redraw_later(wp: *mut c_void, kind: c_int) {
    unsafe { crate::screen::redraw_later(wp, kind) }
}

unsafe extern "C" fn reovim_entry_oldfiles_missing() -> bool {
    unsafe { get_vim_var_list(VV_OLDFILES).is_null() }
}

unsafe extern "C" fn reovim_entry_init_oldfiles() {
    unsafe {
        init_oldfiles_list();
    }
}

unsafe extern "C" fn reovim_entry_redraw_window() {
    unsafe {
        redraw_later(curwin.cast(), UPD_VALID);
    }
}

unsafe extern "C" fn reovim_entry_clear_swap_command() {
    unsafe {
        set_vim_var_string(VV_SWAPCOMMAND, ptr::null(), -1);
    }
}

unsafe extern "C" fn reovim_entry_last_line() {
    unsafe {
        let line_count = *curbuf.add(BUF_ML_LINE_COUNT).cast::<c_int>();
        *curwin.add(WIN_W_CURSOR_LNUM).cast::<c_int>() = line_count;
    }
}

unsafe extern "C" fn reovim_entry_buf_enter() {
    unsafe {
        apply_autocmds(
            EVENT_BUFENTER,
            ptr::null_mut(),
            ptr::null_mut(),
            false,
            curbuf.cast(),
        );
    }
}

unsafe extern "C" fn reovim_entry_first_error() {
    unsafe {
        qf_jump(ptr::null_mut(), 0, 0, false);
    }
}

unsafe extern "C" fn reovim_entry_diff_first_window() {
    unsafe {
        diff_win_options(firstwin.cast(), false);
    }
}

unsafe extern "C" fn reovim_entry_diff_window_valid(window: *mut c_void) -> bool {
    unsafe {
        *window
            .cast::<u8>()
            .add(WIN_W_ARG_IDX_INVALID)
            .cast::<c_int>()
            == 0
    }
}

unsafe extern "C" fn reovim_entry_next_window(window: *mut c_void) -> *mut c_void {
    unsafe { *window.cast::<u8>().add(WIN_W_NEXT).cast::<*mut c_void>() }
}

unsafe extern "C" fn reovim_entry_redraw_all() {
    unsafe {
        redraw_all_later(UPD_NOT_VALID);
    }
}

unsafe extern "C" fn reovim_entry_vim_enter() {
    unsafe {
        set_vim_var_nr(VV_VIM_DID_ENTER, 1);
        apply_autocmds(
            EVENT_VIMENTER,
            ptr::null_mut(),
            ptr::null_mut(),
            false,
            curbuf.cast(),
        );
    }
}

unsafe extern "C" fn reovim_entry_windows_title(_remote: bool) {}

unsafe extern "C" fn reovim_entry_scrollbound_diff() -> bool {
    unsafe {
        *curwin.add(WIN_W_P_DIFF).cast::<c_int>() != 0
            && *curwin.add(WIN_W_P_SCB).cast::<c_int>() != 0
    }
}

unsafe extern "C" fn reovim_entry_stuff_nop() {
    unsafe {
        stuffcharReadbuff(K_NOP);
    }
}

unsafe extern "C" fn reovim_entry_unnamed_clipboard() -> bool {
    unsafe { (cb_flags & (K_OPT_CB_FLAG_UNNAMED | K_OPT_CB_FLAG_UNNAMEDPLUS)) != 0 }
}

unsafe extern "C" fn reovim_entry_log_lua(_caller: *const c_char) {}

static REOVIM_ENTRY_HOST: ReovimEntryHost = ReovimEntryHost {
    init_params: init_params_cb,
    init_startuptime: init_startuptime_cb,
    check_and_set_isatty: check_and_set_isatty_cb,
    command_line_scan: command_line_scan_cb,
    exe_pre_commands: exe_pre_commands_cb,
    set_window_layout: set_window_layout_cb,
    handle_quickfix: handle_quickfix_cb,
    create_windows: create_windows_cb,
    edit_buffers: edit_buffers_cb,
    exe_commands: exe_commands_cb,
    source_startup_scripts: source_startup_scripts_cb,
    get_fname: get_fname_cb,
    edit_stdin: edit_stdin_cb,
    remote_request: remote_request_cb,
    handle_tag: handle_tag_cb,
    set_argf_var: set_argf_var_cb,
    read_stdin: read_stdin_cb,
    equal_arg: reovim_entry_equal_arg,
    missing_lua_arg: reovim_entry_missing_lua_arg,
    stderr_text: reovim_entry_stderr_text,
    timing: reovim_startup_time_msg,
    save_stderr: reovim_entry_save_stderr,
    close_stderr: reovim_entry_close_stderr,
    stdio_channel: reovim_entry_stdio_channel,
    has_files: reovim_entry_has_files,
    has_terminal: reovim_entry_has_terminal,
    program_path: reovim_entry_program_path,
    server_error: reovim_entry_server_error,
    unbuffer_stdout: reovim_entry_unbuffer_stdout,
    set_message_row: reovim_entry_set_message_row,
    save_window_height: reovim_entry_save_window_height,
    open_script_output: reovim_entry_open_script_output,
    script_output_error: reovim_entry_script_output_error,
    mark_init: reovim_entry_mark_init,
    list_swap_files: reovim_entry_list_swap_files,
    oldfiles_missing: reovim_entry_oldfiles_missing,
    init_oldfiles: reovim_entry_init_oldfiles,
    redraw_window: reovim_entry_redraw_window,
    clear_swap_command: reovim_entry_clear_swap_command,
    last_line: reovim_entry_last_line,
    buf_enter: reovim_entry_buf_enter,
    first_error: reovim_entry_first_error,
    diff_first_window: reovim_entry_diff_first_window,
    diff_window_valid: reovim_entry_diff_window_valid,
    next_window: reovim_entry_next_window,
    redraw_all: reovim_entry_redraw_all,
    vim_enter: reovim_entry_vim_enter,
    windows_title: reovim_entry_windows_title,
    scrollbound_diff: reovim_entry_scrollbound_diff,
    stuff_nop: reovim_entry_stuff_nop,
    unnamed_clipboard: reovim_entry_unnamed_clipboard,
    log_lua: reovim_entry_log_lua,
};

// ============================================================================
// Exported C ABI functions (22/22 from upstream/neovim/src/nvim/main.c)
// ============================================================================

#[unsafe(no_mangle)]
pub unsafe extern "C" fn event_init() {
    unsafe {
        let events_ptr = (&raw const main_loop)
            .cast::<u8>()
            .add(LOOP_EVENTS_OFFSET)
            .cast::<*mut c_void>();
        reovim_event_init(
            (&raw mut main_loop).cast(),
            events_ptr,
            &raw mut resize_events,
        );
        reovim_startup_time_msg(c"event init".as_ptr());
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn early_init(paramp: *mut StartupParams) {
    unsafe {
        let host = ReovimEarly {
            starttime: VV_STARTTIME,
            args: (&raw mut global_alist).cast(),
            args_id: (&raw mut global_alist)
                .cast::<u8>()
                .add(ALIST_ID_OFFSET)
                .cast::<c_int>(),
            path: init_path,
            windows_version: None,
            timing: reovim_startup_time_msg,
        };
        reovim_early_init(!paramp.is_null() && (*paramp).clean, argv0, &host);
    }
}

#[cfg(all(feature = "nvim-main", not(test)))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    unsafe {
        argv0 = *argv;
        let mut params: StartupParams = MaybeUninit::zeroed().assume_init();
        reovim_main_entry(
            argc,
            argv,
            &mut params,
            c"main".as_ptr(),
            &raw const REOVIM_ENTRY_HOST,
        );
        reovim_startup_time_msg(c"before starting main loop".as_ptr());
        normal_enter(false, false);
        0
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_exit(r: c_int) -> ! {
    unsafe {
        let code = reovim_os_exit(r, event_teardown, reovim_exit_drain_output);
        exit(code)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn getout(exitval: c_int) -> ! {
    unsafe {
        debug_assert!(ui_client_channel_id == 0);
        let code = reovim_getout(exitval);
        os_exit(code)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn preserve_exit(errmsg: *const c_char) -> ! {
    unsafe { reovim_preserve_exit(errmsg) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_set_status(status: c_int) {
    unsafe {
        set_vim_var_type(VV_EXITING, VAR_NUMBER);
        set_vim_var_nr(VV_EXITING, i64::from(status));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_reason_empty() -> bool {
    unsafe { *get_vim_var_str(VV_EXITREASON) == 0 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_set_quit_reason() {
    unsafe {
        set_vim_var_string(VV_EXITREASON, c"quit".as_ptr(), 4);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_next_tab(handle: *mut c_void) -> *mut c_void {
    unsafe { *handle.cast::<u8>().add(TAB_TP_NEXT).cast::<*mut c_void>() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_first_window(handle: *mut c_void) -> *mut c_void {
    unsafe {
        if handle == curtab {
            firstwin.cast()
        } else {
            *handle
                .cast::<u8>()
                .add(TAB_TP_FIRSTWIN)
                .cast::<*mut c_void>()
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_next_window(window: *mut c_void) -> *mut c_void {
    unsafe { *window.cast::<u8>().add(WIN_W_NEXT).cast::<*mut c_void>() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_window_buffer(window: *mut c_void) -> *mut c_void {
    unsafe { *window.cast::<u8>().add(WIN_W_BUFFER).cast::<*mut c_void>() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_next_buffer(buffer: *mut c_void) -> *mut c_void {
    unsafe { *buffer.cast::<u8>().add(BUF_B_NEXT).cast::<*mut c_void>() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_buffer_loaded(buffer: *mut c_void) -> bool {
    unsafe { !(*buffer.cast::<u8>().add(BUF_ML_MFP).cast::<*mut c_void>()).is_null() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_buffer_has_swap(buffer: *mut c_void) -> bool {
    unsafe {
        let mfp = *buffer.cast::<u8>().add(BUF_ML_MFP).cast::<*mut u8>();
        !mfp.is_null() && !(*mfp.add(MEMFILE_MF_FNAME).cast::<*mut c_char>()).is_null()
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_changedtick(buffer: *mut c_void) -> i64 {
    unsafe { *buffer.cast::<u8>().add(BUF_CHANGEDTICK).cast::<i64>() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_buffer_event(buffer: *mut c_void, unload: bool) -> bool {
    unsafe {
        let mut bufref = [0u64; 2];
        set_bufref(bufref.as_mut_ptr().cast(), buffer);
        let fname = *buffer.cast::<u8>().add(BUF_B_FNAME).cast::<*mut c_char>();
        apply_autocmds(
            if unload {
                EVENT_BUFUNLOAD
            } else {
                EVENT_BUFWINLEAVE
            },
            fname,
            fname,
            false,
            buffer,
        );
        bufref_valid(bufref.as_mut_ptr().cast())
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_vimleave(pre: bool) {
    unsafe {
        apply_autocmds(
            if pre {
                EVENT_VIMLEAVEPRE
            } else {
                EVENT_VIMLEAVE
            },
            ptr::null_mut(),
            ptr::null_mut(),
            false,
            curbuf.cast(),
        );
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_shada_enabled() -> bool {
    unsafe { !p_shada.is_null() && *p_shada != 0 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_restore_title() {
    unsafe {
        let title = cstr_as_string(p_titleold);
        crate::ui::retired::ui_call_set_title(crate::decoration::ApiString {
            data: title.data.cast(),
            size: title.size,
        });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_exit_stderr(message: *const c_char) {
    unsafe {
        fputs(message, c_stderr());
    }
}
