//! Direct C entry points, globals (`exestack`, `script_items`), and host structs for retired `runtime.c`.
use super::{
    Fields as StackFields, IObuff, NameBuff, add_win_cmd_modifiers, autoload,
    cache::{self, Cache, SearchPath},
    cmdmod,
    commands::{self, Commands},
    complete, defaults,
    engine::Layout as EngineLayout,
    fdopen, fgets,
    lines::{self, Layout as CookieLayout},
    named, p_enc, pack,
    reader::{self, Reader},
    script_info::{self, Info as ScriptInfoHost},
    scripts::{self, Layout as ScriptLayout},
    search::{self, Search},
    source::{self, Callback as SearchCallback},
    time_msg,
};
use crate::{
    allocation::Arena,
    api::helpers::api_clear_error,
    command::{lines::Getter, ranges::Exarg},
    decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString},
    environment::expand::expand_env,
    garray::GArray,
    lua::converter::executor::nlua_exec,
    message::{FormatArg, emsg, semsg_fmt, smsg_fmt},
    shada::{verbose_enter, verbose_leave},
    value::{
        List, Value,
        expression::evaluator::{parser::ScriptContext, provider::StackEntry},
        window::reovim_window_host,
    },
};
use core::{
    ffi::c_void,
    mem::{offset_of, size_of},
    ptr,
};
use std::sync::OnceLock;

#[cfg(target_os = "macos")]
const MAXPATHL: usize = 1024;
#[cfg(all(unix, not(target_os = "macos")))]
const MAXPATHL: usize = 4096;
#[cfg(windows)]
const MAXPATHL: usize = 1024;

const IOBUFF_SIZE: usize = 1025;
const NAMEBUFF_SIZE: usize = 4096;
const K_OPT_RUNTIMEPATH: i32 = 242;
const EVENT_SOURCECMD: i32 = 103;
const EVENT_SOURCEPOST: i32 = 104;
const EVENT_SOURCEPRE: i32 = 105;
const EXPAND_RUNTIME: i32 = 51;
const EXPAND_XP_PATTERN_OFF: usize = 0;
const EXPAND_XP_CONTEXT_OFF: usize = 8;

const UFUNC_UF_SCRIPT_CTX_OFF: usize = 184;
const UFUNC_UF_NAME_EXP_OFF: usize = 224;
const UFUNC_UF_NAMELEN_OFF: usize = 232;
const UFUNC_UF_NAME_OFF: usize = 240;
const AUTOPATCMD_SCRIPT_CTX_OFF: usize = 64;

const SCRIPTITEM_SIZE: usize = 128;
const SCRIPTITEM_SN_VARS_OFF: usize = 0;
const SCRIPTITEM_SN_NAME_OFF: usize = 8;
const SCRIPTITEM_SN_LUA_OFF: usize = 16;
const SCRIPTITEM_SN_PROF_ON_OFF: usize = 17;
const SCRIPTITEM_SN_PR_FORCE_OFF: usize = 18;
const SCRIPTITEM_SN_PR_COUNT_OFF: usize = 36;
const SCRIPTITEM_SN_PR_TOTAL_OFF: usize = 40;
const SCRIPTITEM_SN_PR_SELF_OFF: usize = 48;
const SCRIPTITEM_SN_PR_START_OFF: usize = 56;
const SCRIPTITEM_SN_PR_CHILDREN_OFF: usize = 64;
const SCRIPTITEM_SN_PRL_GA_OFF: usize = 72;
const SCRIPTVAR_SV_DICT_OFF: usize = 24;

#[cfg(unix)]
const OPEN_FLAGS: i32 = 0; // O_RDONLY
#[cfg(windows)]
const OPEN_FLAGS: i32 = 0x8080; // O_RDONLY | O_BINARY | O_NOINHERIT

#[repr(C)]
struct SourceCookie {
    fp: *mut c_void,
    nextline: *mut u8,
    sourcing_lnum: i32,
    finished: bool,
    source_from_buf_or_str: bool,
    buf_lnum: i32,
    buflines: GArray,
    #[cfg(windows)]
    fileformat: i32,
    #[cfg(windows)]
    error: bool,
    breakpoint: i32,
    fname: *mut u8,
    dbg_tick: i32,
    level: i32,
    conv: [u64; 3], // vimconv_T (24 bytes)
}

#[unsafe(no_mangle)]
pub static mut exestack: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 32,
    growsize: 50,
    data: ptr::null_mut(),
};

#[unsafe(no_mangle)]
pub static mut script_items: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: size_of::<*mut c_void>() as i32,
    growsize: 20,
    data: ptr::null_mut(),
};

static mut RUNTIME_SEARCH_PATH: SearchPath = SearchPath {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
static mut RUNTIME_SEARCH_PATH_THREAD: SearchPath = SearchPath {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
static mut RUNTIME_SEARCH_PATH_VALID: bool = false;
static mut RUNTIME_SEARCH_PATH_VALID_THREAD: bool = false;
static mut RUNTIME_SEARCH_PATH_REF: *mut i32 = ptr::null_mut();
static mut RUNTIME_SEARCH_PATH_MUTEX: [u64; 12] = [0; 12]; // uv_mutex_t (64 bytes on macOS/Linux)
static mut LAST_CURRENT_SID_SEQ: i32 = 0;
static mut RUNTIME_EXPAND_FLAGS: i32 = 0;

unsafe extern "C-unwind" fn source_command_error(kind: i32, filename: *const u8) {
    unsafe {
        match kind {
            0 => {
                emsg(c"E481: No range allowed".as_ptr().cast());
            }
            1 => {
                emsg(c"E471: Argument required".as_ptr().cast());
            }
            2 => {
                semsg_fmt(
                    c"E484: Can't open file %s".as_ptr().cast(),
                    &[FormatArg::Str(filename)],
                );
            }
            3 => {
                emsg(
                    c"E167: :scriptencoding used outside of a sourced file"
                        .as_ptr()
                        .cast(),
                );
            }
            4 => {
                emsg(
                    c"E168: :finish used outside of a sourced file"
                        .as_ptr()
                        .cast(),
                );
            }
            _ => {}
        }
    }
}

unsafe extern "C" fn expand_script_name(name: *const u8) {
    unsafe {
        expand_env(name, &raw mut NameBuff, MAXPATHL as i32);
    }
}

unsafe extern "C-unwind" fn script_id_error(value: *const u8) {
    unsafe {
        if value.is_null() {
            let _ = emsg(c"E474: Invalid argument".as_ptr().cast());
        } else {
            semsg_fmt(
                c"E475: Invalid value for argument %s: %s".as_ptr().cast(),
                &[
                    FormatArg::Str(c"sid".as_ptr().cast()),
                    FormatArg::Str(value),
                ],
            );
        }
    }
}

unsafe extern "C" fn script_message(index: i32) -> *mut u8 {
    const MESSAGES: &[Option<&core::ffi::CStr>] = &[
        Some(c"anonymous :source (script id %d)"),
        Some(c"modeline"),
        Some(c"--cmd argument"),
        Some(c"-c argument"),
        Some(c"environment variable"),
        Some(c"error handler"),
        None,
        Some(c"changed window size"),
        Some(c"Lua"),
        Some(c"API client (channel id %llu)"),
        Some(c"anonymous :source"),
    ];
    MESSAGES[index as usize].map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast())
}

unsafe extern "C" fn runtime_path_message(
    kind: i32,
    first: *const u8,
    second: *const u8,
    third: *const u8,
) {
    unsafe {
        if kind == 3 {
            let label = if first.is_null() {
                c"runtime path".as_ptr().cast()
            } else {
                first
            };
            semsg_fmt(
                c"E919: Directory not found in '%s': \"%s\"".as_ptr().cast(),
                &[FormatArg::Str(label), FormatArg::Str(second)],
            );
            return;
        }
        verbose_enter();
        match kind {
            0 => {
                if !second.is_null() && *second != 0 {
                    smsg_fmt(
                        0,
                        c"Searching for \"%s\" under \"%s\" in \"%s\""
                            .as_ptr()
                            .cast(),
                        &[
                            FormatArg::Str(first),
                            FormatArg::Str(second),
                            FormatArg::Str(third),
                        ],
                    );
                } else {
                    smsg_fmt(
                        0,
                        c"Searching for \"%s\" in \"%s\"".as_ptr().cast(),
                        &[FormatArg::Str(first), FormatArg::Str(third)],
                    );
                }
            }
            1 => {
                smsg_fmt(
                    0,
                    c"Searching for \"%s\" in runtime path".as_ptr().cast(),
                    &[FormatArg::Str(first)],
                );
            }
            2 => {
                smsg_fmt(
                    0,
                    c"Searching for \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(first)],
                );
            }
            4 => {
                smsg_fmt(
                    0,
                    c"not found in '%s': \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(first), FormatArg::Str(second)],
                );
            }
            5 => {
                smsg_fmt(
                    0,
                    c"not found in runtime path: \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(second)],
                );
            }
            _ => {}
        }
        verbose_leave();
    }
}

unsafe extern "C-unwind" fn source_range_is_lua(eap: *const c_void) -> bool {
    unsafe {
        let e = &*eap.cast::<Exarg>();
        let curbuf = *reovim_window_host.current_buf;
        let handle = *curbuf.byte_add(reovim_window_host.buf_number).cast::<i32>();
        let mut items = [
            ApiObject {
                kind: 2,
                data: ApiData {
                    integer: i64::from(handle),
                },
            },
            ApiObject {
                kind: 2,
                data: ApiData {
                    integer: i64::from(e.line1),
                },
            },
            ApiObject {
                kind: 2,
                data: ApiData {
                    integer: i64::from(e.line2),
                },
            },
        ];
        let args = ApiArray {
            size: 3,
            capacity: 3,
            items: items.as_mut_ptr(),
        };
        let code = b"return require('vim._core.util').source_is_lua(...)";
        let script = ApiString {
            data: code.as_ptr().cast_mut(),
            size: code.len(),
        };
        let mut err = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let result = nlua_exec(
            script,
            c"source_is_lua".as_ptr().cast(),
            args,
            1, // kRetNilBool
            ptr::null_mut(),
            &raw mut err,
        );
        let lua = err.kind == -1 && result.kind == 1 && result.data.boolean;
        api_clear_error(&raw mut err);
        lua
    }
}

unsafe fn sourcing_top() -> (*const u8, i64) {
    unsafe {
        let len = exestack.len;
        if len <= 0 || exestack.data.is_null() {
            return (ptr::null(), 0);
        }
        let top = exestack.data.cast::<StackEntry>().add((len - 1) as usize);
        ((*top).name.cast_const(), i64::from((*top).line))
    }
}

unsafe extern "C-unwind" fn source_message(kind: i32, name: *const u8) {
    unsafe {
        let (sname, slnum) = sourcing_top();
        match kind {
            0 => {
                smsg_fmt(
                    0,
                    c"Cannot source a directory: \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            1 => {
                if sname.is_null() {
                    smsg_fmt(
                        0,
                        c"could not source \"%s\"".as_ptr().cast(),
                        &[FormatArg::Str(name)],
                    );
                } else {
                    smsg_fmt(
                        0,
                        c"line %llu: could not source \"%s\"".as_ptr().cast(),
                        &[FormatArg::Unsigned(slnum as u64), FormatArg::Str(name)],
                    );
                }
            }
            2 => {
                if sname.is_null() {
                    smsg_fmt(
                        0,
                        c"sourcing \"%s\"".as_ptr().cast(),
                        &[FormatArg::Str(name)],
                    );
                } else {
                    smsg_fmt(
                        0,
                        c"line %llu: sourcing \"%s\"".as_ptr().cast(),
                        &[FormatArg::Unsigned(slnum as u64), FormatArg::Str(name)],
                    );
                }
            }
            3 => {
                smsg_fmt(
                    0,
                    c"finished sourcing %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
                if !sname.is_null() {
                    smsg_fmt(
                        0,
                        c"continuing in %s".as_ptr().cast(),
                        &[FormatArg::Str(sname)],
                    );
                }
            }
            4 => {
                emsg(c"Interrupted".as_ptr().cast());
            }
            _ => {}
        }
    }
}

unsafe extern "C-unwind" fn source_time_message(name: *const u8, start: *mut u64) {
    unsafe {
        let s = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let prefix = b"sourcing ";
        let io = core::slice::from_raw_parts_mut(&raw mut IObuff, IOBUFF_SIZE);
        let p_len = prefix.len().min(IOBUFF_SIZE - 1);
        io[..p_len].copy_from_slice(&prefix[..p_len]);
        let n_len = s.len().min(IOBUFF_SIZE - 1 - p_len);
        io[p_len..p_len + n_len].copy_from_slice(&s[..n_len]);
        io[p_len + n_len] = 0;
        time_msg(&raw const IObuff, start.cast());
    }
}

unsafe extern "C" fn source_check_stack(_before: i32) {}

unsafe extern "C" fn source_fgets(fp: *mut c_void, buf: *mut u8, capacity: i32) -> i32 {
    unsafe {
        if !fgets(buf, capacity, fp).is_null() {
            return 1;
        }
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::Interrupted {
            -1
        } else {
            0
        }
    }
}

unsafe extern "C-unwind" fn source_separator_warning() {}

unsafe impl Send for CookieLayout {}
unsafe impl Sync for CookieLayout {}
unsafe impl Send for Commands {}
unsafe impl Sync for Commands {}
unsafe impl Send for StackFields {}
unsafe impl Sync for StackFields {}
unsafe impl Send for ScriptInfoHost {}
unsafe impl Sync for ScriptInfoHost {}
unsafe impl Send for ScriptLayout {}
unsafe impl Sync for ScriptLayout {}
unsafe impl Send for Search {}
unsafe impl Sync for Search {}
unsafe impl Send for Cache {}
unsafe impl Sync for Cache {}
unsafe impl Send for EngineLayout {}
unsafe impl Sync for EngineLayout {}
unsafe impl Send for Reader {}
unsafe impl Sync for Reader {}

static COOKIE: CookieLayout = CookieLayout {
    line: offset_of!(SourceCookie, sourcing_lnum),
    finished: offset_of!(SourceCookie, finished),
    from_buffer: offset_of!(SourceCookie, source_from_buf_or_str),
    buf_line: offset_of!(SourceCookie, buf_lnum),
    lines: offset_of!(SourceCookie, buflines),
    breakpoint: offset_of!(SourceCookie, breakpoint),
    tick: offset_of!(SourceCookie, dbg_tick),
    level: offset_of!(SourceCookie, level),
};

static COMMANDS: OnceLock<Commands> = OnceLock::new();

static STACK_FIELDS: StackFields = StackFields {
    name: UFUNC_UF_NAME_OFF,
    expanded: UFUNC_UF_NAME_EXP_OFF,
    name_length: UFUNC_UF_NAMELEN_OFF,
    function_context: UFUNC_UF_SCRIPT_CTX_OFF,
    autocmd_context: AUTOPATCMD_SCRIPT_CTX_OFF,
    script_name: SCRIPTITEM_SN_NAME_OFF,
};

static SCRIPT_INFO: OnceLock<ScriptInfoHost> = OnceLock::new();
static SCRIPT_LAYOUT: OnceLock<ScriptLayout> = OnceLock::new();

static SEARCH: Search = Search {
    limit: MAXPATHL,
    runtime_option: K_OPT_RUNTIMEPATH,
    message: runtime_path_message,
};

static CACHE: Cache = Cache {
    main: &raw mut RUNTIME_SEARCH_PATH,
    thread: &raw mut RUNTIME_SEARCH_PATH_THREAD,
    valid: &raw mut RUNTIME_SEARCH_PATH_VALID,
    thread_valid: &raw mut RUNTIME_SEARCH_PATH_VALID_THREAD,
    reference: &raw mut RUNTIME_SEARCH_PATH_REF,
    mutex: (&raw mut RUNTIME_SEARCH_PATH_MUTEX).cast(),
};

static ENGINE: OnceLock<EngineLayout> = OnceLock::new();

#[cfg(windows)]
const READER_FORMAT_OFF: usize = offset_of!(SourceCookie, fileformat);
#[cfg(not(windows))]
const READER_FORMAT_OFF: usize = usize::MAX;

#[cfg(windows)]
const READER_ERROR_OFF: usize = offset_of!(SourceCookie, error);
#[cfg(not(windows))]
const READER_ERROR_OFF: usize = usize::MAX;

static READER: Reader = Reader {
    file: offset_of!(SourceCookie, fp),
    next: offset_of!(SourceCookie, nextline),
    name: offset_of!(SourceCookie, fname),
    conversion: offset_of!(SourceCookie, conv),
    format: READER_FORMAT_OFF,
    error: READER_ERROR_OFF,
    read: source_fgets,
    warn_separator: source_separator_warning,
};

pub(super) fn cookie() -> &'static CookieLayout {
    &COOKIE
}

unsafe extern "C" fn add_win_cmd_modifiers_wrap(
    buf: *mut u8,
    cmod: *const c_void,
    multi_mods: *mut bool,
) -> usize {
    unsafe { add_win_cmd_modifiers(buf, cmod.cast(), multi_mods) }
}

pub(super) fn commands_host() -> &'static Commands {
    COMMANDS.get_or_init(|| unsafe {
        Commands {
            full_name: reovim_window_host.buffer_full_name,
            buffer_id: reovim_window_host.buf_number,
            conversion: offset_of!(SourceCookie, conv),
            io: &raw mut IObuff,
            io_size: IOBUFF_SIZE,
            encoding: &raw const p_enc,
            modifiers: (&raw const cmdmod).cast(),
            options_script: c"$VIMRUNTIME/scripts/optwin.lua".as_ptr().cast_mut().cast(),
            open_flags: OPEN_FLAGS,
            read_mode: c"rb".as_ptr().cast(),
            open_stream: fdopen,
            add_modifiers: add_win_cmd_modifiers_wrap,
            error: source_command_error,
        }
    })
}

pub(super) fn stack_fields() -> &'static StackFields {
    &STACK_FIELDS
}

pub(super) fn script_info_host() -> &'static ScriptInfoHost {
    SCRIPT_INFO.get_or_init(|| ScriptInfoHost {
        variables: SCRIPTITEM_SN_VARS_OFF,
        dict: SCRIPTVAR_SV_DICT_OFF,
        file: &raw mut NameBuff,
        file_size: NAMEBUFF_SIZE,
        io: &raw mut IObuff,
        io_size: IOBUFF_SIZE,
        expand: expand_script_name,
        error: script_id_error,
    })
}

pub(super) fn script_layout() -> &'static ScriptLayout {
    SCRIPT_LAYOUT.get_or_init(|| ScriptLayout {
        size: SCRIPTITEM_SIZE,
        lua: SCRIPTITEM_SN_LUA_OFF,
        profiling: SCRIPTITEM_SN_PROF_ON_OFF,
        variables: SCRIPTITEM_SN_VARS_OFF,
        profile_lines: SCRIPTITEM_SN_PRL_GA_OFF,
        io: &raw mut IObuff,
        io_size: IOBUFF_SIZE,
        message: script_message,
    })
}

pub(super) fn search_host() -> &'static Search {
    &SEARCH
}

pub(super) fn cache_host() -> &'static Cache {
    &CACHE
}

pub(super) fn engine_host() -> &'static EngineLayout {
    ENGINE.get_or_init(|| unsafe {
        EngineLayout {
            cookie_size: size_of::<SourceCookie>(),
            conv_offset: offset_of!(SourceCookie, conv),
            ft: reovim_window_host.buffer_filetype,
            fname: reovim_window_host.buf_fname,
            lua: SCRIPTITEM_SN_LUA_OFF,
            prof: SCRIPTITEM_SN_PROF_ON_OFF,
            force: SCRIPTITEM_SN_PR_FORCE_OFF,
            count: SCRIPTITEM_SN_PR_COUNT_OFF,
            total: SCRIPTITEM_SN_PR_TOTAL_OFF,
            own: SCRIPTITEM_SN_PR_SELF_OFF,
            start: SCRIPTITEM_SN_PR_START_OFF,
            children: SCRIPTITEM_SN_PR_CHILDREN_OFF,
            source_cmd: EVENT_SOURCECMD,
            source_pre: EVENT_SOURCEPRE,
            source_post: EVENT_SOURCEPOST,
            sequence: &raw mut LAST_CURRENT_SID_SEQ,
            range_is_lua: source_range_is_lua,
            message: source_message,
            time_message: source_time_message,
            check_stack: source_check_stack,
        }
    })
}

pub(super) fn reader_host() -> &'static Reader {
    &READER
}

#[unsafe(export_name = "ExpandPackAddDir")]
pub unsafe extern "C" fn c_expand_packadd_dir(
    pat: *mut u8,
    num_file: *mut i32,
    file: *mut *mut *mut u8,
) -> i32 {
    unsafe { complete::reovim_expand_packadd_dir(pat, num_file, file) }
}
#[unsafe(export_name = "ExpandRTDir")]
pub unsafe extern "C" fn c_expand_rt_dir(
    pat: *mut u8,
    flags: i32,
    num_file: *mut i32,
    file: *mut *mut *mut u8,
    dirnames: *mut *mut u8,
) -> i32 {
    unsafe { complete::reovim_expand_rt_dir(pat, flags, num_file, file, dirnames.cast()) }
}
#[unsafe(export_name = "add_pack_start_dirs")]
pub unsafe extern "C" fn c_add_pack_start_dirs() {
    unsafe { pack::reovim_add_pack_start_dirs() }
}
#[unsafe(export_name = "autoload_name")]
pub unsafe extern "C" fn c_autoload_name(name: *const u8, name_len: usize) -> *mut u8 {
    unsafe { autoload::reovim_autoload_name(name, name_len) }
}
#[unsafe(export_name = "cmd_source_buffer")]
pub unsafe extern "C-unwind" fn c_cmd_source_buffer(eap: *const Exarg, ex_lua: bool) {
    unsafe { commands::reovim_cmd_source_buffer(eap, ex_lua) }
}
#[unsafe(export_name = "did_set_runtimepackpath")]
pub unsafe extern "C" fn c_did_set_runtimepackpath(_args: *mut c_void) -> *const u8 {
    unsafe { cache::reovim_did_set_runtimepackpath() }
}
#[unsafe(export_name = "do_finish")]
pub unsafe extern "C-unwind" fn c_do_finish(eap: *mut Exarg, reanimate: bool) {
    unsafe { commands::reovim_do_finish(eap, reanimate) }
}
#[unsafe(export_name = "do_in_path")]
pub unsafe extern "C" fn c_do_in_path(
    path: *const u8,
    prefix: *const u8,
    name: *mut u8,
    flags: i32,
    callback: SearchCallback,
    cookie: *mut c_void,
) -> i32 {
    unsafe { search::reovim_do_in_path(path, prefix, name, flags, callback, cookie) }
}
#[unsafe(export_name = "do_in_path_and_pp")]
pub unsafe extern "C" fn c_do_in_path_and_pp(
    path: *mut u8,
    name: *mut u8,
    flags: i32,
    callback: SearchCallback,
    cookie: *mut c_void,
) -> i32 {
    unsafe { source::reovim_do_in_path_and_pp(path, name, flags, callback, cookie) }
}
#[unsafe(export_name = "do_in_runtimepath")]
pub unsafe extern "C" fn c_do_in_runtimepath(
    name: *mut u8,
    flags: i32,
    callback: SearchCallback,
    cookie: *mut c_void,
) -> i32 {
    unsafe { source::reovim_do_in_runtimepath(name, flags, callback, cookie) }
}
#[unsafe(export_name = "do_source")]
pub unsafe extern "C-unwind" fn c_do_source(
    fname: *mut u8,
    check_other: bool,
    is_vimrc: i32,
    ret_sid: *mut i32,
) -> i32 {
    unsafe { commands::reovim_do_source(fname, check_other, is_vimrc, ret_sid) }
}
#[unsafe(export_name = "do_source_str")]
pub unsafe extern "C-unwind" fn c_do_source_str(str_: *const u8, traceback_name: *mut u8) -> i32 {
    unsafe { commands::reovim_do_source_str(str_, traceback_name) }
}
#[unsafe(export_name = "estack_init")]
pub unsafe extern "C" fn c_estack_init() {
    unsafe { super::reovim_estack_init() }
}
#[unsafe(export_name = "estack_pop")]
pub unsafe extern "C" fn c_estack_pop() {
    unsafe { super::reovim_estack_pop() }
}
#[unsafe(export_name = "estack_push")]
pub unsafe extern "C" fn c_estack_push(kind: i32, name: *mut u8, lnum: i32) -> *mut StackEntry {
    unsafe { super::reovim_estack_push(kind, name, lnum) }
}
#[unsafe(export_name = "estack_push_ufunc")]
pub unsafe extern "C" fn c_estack_push_ufunc(ufunc: *mut c_void, lnum: i32) {
    unsafe { super::reovim_estack_push_ufunc(ufunc, lnum) }
}
#[unsafe(export_name = "estack_sfile")]
pub unsafe extern "C" fn c_estack_sfile(which: i32) -> *mut u8 {
    unsafe { super::reovim_estack_sfile(which) }
}
#[unsafe(export_name = "ex_finish")]
pub unsafe extern "C-unwind" fn c_ex_finish(eap: *mut Exarg) {
    unsafe { commands::reovim_ex_finish(eap) }
}
#[unsafe(export_name = "ex_options")]
pub unsafe extern "C-unwind" fn c_ex_options(_eap: *mut Exarg) {
    unsafe { commands::reovim_ex_options() }
}
#[unsafe(export_name = "ex_packadd")]
pub unsafe extern "C" fn c_ex_packadd(eap: *mut Exarg) {
    unsafe { pack::reovim_ex_packadd(eap) }
}
#[unsafe(export_name = "ex_packloadall")]
pub unsafe extern "C" fn c_ex_packloadall(eap: *mut Exarg) {
    unsafe { pack::reovim_ex_packloadall(eap) }
}
#[unsafe(export_name = "ex_runtime")]
pub unsafe extern "C" fn c_ex_runtime(eap: *mut Exarg) {
    unsafe { source::reovim_ex_runtime(eap) }
}
#[unsafe(export_name = "ex_scriptencoding")]
pub unsafe extern "C-unwind" fn c_ex_scriptencoding(eap: *mut Exarg) {
    unsafe { commands::reovim_ex_scriptencoding(eap) }
}
#[unsafe(export_name = "ex_scriptnames")]
pub unsafe extern "C-unwind" fn c_ex_scriptnames(eap: *mut Exarg) {
    unsafe { script_info::reovim_ex_scriptnames(eap) }
}
#[unsafe(export_name = "ex_source")]
pub unsafe extern "C-unwind" fn c_ex_source(eap: *mut Exarg) {
    unsafe { commands::reovim_ex_source(eap) }
}
#[unsafe(export_name = "expand_runtime_cmd")]
pub unsafe extern "C" fn c_expand_runtime_cmd(
    pat: *mut u8,
    num_matches: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { complete::reovim_expand_runtime_cmd(pat, RUNTIME_EXPAND_FLAGS, num_matches, matches) }
}
#[unsafe(export_name = "f_getscriptinfo")]
pub unsafe extern "C-unwind" fn c_f_getscriptinfo(
    argvars: *const Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    unsafe { script_info::reovim_f_getscriptinfo(argvars, rettv) }
}
#[unsafe(export_name = "f_getstacktrace")]
pub unsafe extern "C" fn c_f_getstacktrace(
    _argvars: *const Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    unsafe { super::reovim_f_getstacktrace(rettv) }
}
#[unsafe(export_name = "find_script_by_name")]
pub unsafe extern "C" fn c_find_script_by_name(name: *const u8) -> i32 {
    unsafe { scripts::reovim_find_script_by_name(name) }
}
#[unsafe(export_name = "free_autoload_scriptnames")]
pub unsafe extern "C" fn c_free_autoload_scriptnames() {
    unsafe { autoload::reovim_free_autoload_scriptnames() }
}
#[unsafe(export_name = "get_lib_dir")]
pub unsafe extern "C" fn c_get_lib_dir() -> *mut u8 {
    unsafe { defaults::reovim_get_lib_dir() }
}
#[unsafe(export_name = "get_scriptname")]
pub unsafe extern "C" fn c_get_scriptname(
    script_ctx: ScriptContext,
    should_free: *mut bool,
) -> *mut u8 {
    unsafe { scripts::reovim_get_scriptname(script_ctx, should_free) }
}
#[unsafe(export_name = "get_sourced_lnum")]
pub unsafe extern "C" fn c_get_sourced_lnum(fgetline: Option<Getter>, cookie: *mut c_void) -> i32 {
    unsafe { lines::reovim_get_sourced_lnum(fgetline, cookie) }
}
#[unsafe(export_name = "getsourceline")]
pub unsafe extern "C-unwind" fn c_getsourceline(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    unsafe { reader::reovim_getsourceline(c, cookie, indent, do_concat) }
}
#[unsafe(export_name = "load_plugins")]
pub unsafe extern "C" fn c_load_plugins() {
    unsafe { pack::reovim_load_plugins() }
}
#[unsafe(export_name = "load_start_packages")]
pub unsafe extern "C" fn c_load_start_packages() {
    unsafe { pack::reovim_load_start_packages() }
}
#[unsafe(export_name = "new_script_item")]
pub unsafe extern "C" fn c_new_script_item(name: *mut u8, sid_out: *mut i32) -> *mut c_void {
    unsafe { scripts::reovim_new_script_item(name, sid_out) }
}
#[unsafe(export_name = "runtime_get_named")]
pub unsafe extern "C" fn c_runtime_get_named(
    lua: bool,
    pat: ApiArray,
    all: bool,
    arena: *mut Arena,
) -> ApiArray {
    unsafe { named::reovim_runtime_get_named(lua, pat, all, arena) }
}
#[unsafe(export_name = "runtime_get_named_thread")]
pub unsafe extern "C" fn c_runtime_get_named_thread(
    lua: bool,
    pat: ApiArray,
    all: bool,
) -> ApiArray {
    unsafe { named::reovim_runtime_get_named_thread(lua, pat, all) }
}
#[unsafe(export_name = "runtime_init")]
pub unsafe extern "C" fn c_runtime_init() {
    unsafe { cache::reovim_runtime_init() }
}
#[unsafe(export_name = "runtime_inspect")]
pub unsafe extern "C" fn c_runtime_inspect(arena: *mut Arena) -> ApiArray {
    unsafe { named::reovim_runtime_inspect(arena) }
}
#[unsafe(export_name = "runtime_search_path_validate")]
pub unsafe extern "C" fn c_runtime_search_path_validate() {
    unsafe { cache::reovim_runtime_search_path_validate() }
}
#[unsafe(export_name = "runtimepath_default")]
pub unsafe extern "C" fn c_runtimepath_default(clean_arg: bool) -> *mut u8 {
    unsafe { defaults::reovim_runtimepath_default(clean_arg) }
}
#[unsafe(export_name = "script_autoload")]
pub unsafe extern "C" fn c_script_autoload(name: *const u8, name_len: usize, reload: bool) -> bool {
    unsafe { autoload::reovim_script_autoload(name, name_len, reload) }
}
#[unsafe(export_name = "script_is_lua")]
pub unsafe extern "C" fn c_script_is_lua(sid: i32) -> bool {
    unsafe { scripts::reovim_script_is_lua(sid) }
}
#[unsafe(export_name = "set_context_in_runtime_cmd")]
pub unsafe extern "C" fn c_set_context_in_runtime_cmd(xp: *mut c_void, arg: *const u8) {
    unsafe {
        let xp_context = xp.byte_add(EXPAND_XP_CONTEXT_OFF).cast::<i32>();
        let xp_pattern = xp.byte_add(EXPAND_XP_PATTERN_OFF).cast::<*mut u8>();
        source::reovim_set_context_in_runtime_cmd(
            arg.cast_mut(),
            &raw mut RUNTIME_EXPAND_FLAGS,
            xp_context,
            EXPAND_RUNTIME,
            xp_pattern,
        );
    }
}
#[unsafe(export_name = "source_breakpoint")]
pub unsafe extern "C" fn c_source_breakpoint(cookie: *mut c_void) -> *mut i32 {
    unsafe { lines::reovim_source_breakpoint(cookie) }
}
#[unsafe(export_name = "source_dbg_tick")]
pub unsafe extern "C" fn c_source_dbg_tick(cookie: *mut c_void) -> *mut i32 {
    unsafe { lines::reovim_source_dbg_tick(cookie) }
}
#[unsafe(export_name = "source_finished")]
pub unsafe extern "C" fn c_source_finished(fgetline: Option<Getter>, cookie: *mut c_void) -> bool {
    unsafe { lines::reovim_source_finished(fgetline, cookie) }
}
#[unsafe(export_name = "source_in_path_vim_lua")]
pub unsafe extern "C" fn c_source_in_path_vim_lua(path: *mut u8, name: *mut u8, flags: i32) -> i32 {
    unsafe { source::reovim_source_in_path_vim_lua(path, name, flags) }
}
#[unsafe(export_name = "source_level")]
pub unsafe extern "C" fn c_source_level(cookie: *mut c_void) -> i32 {
    unsafe { lines::reovim_source_level(cookie) }
}
#[unsafe(export_name = "source_runtime")]
pub unsafe extern "C" fn c_source_runtime(name: *mut u8, flags: i32) -> i32 {
    unsafe { source::reovim_source_runtime(name, flags) }
}
#[unsafe(export_name = "source_runtime_vim_lua")]
pub unsafe extern "C" fn c_source_runtime_vim_lua(name: *mut u8, flags: i32) -> i32 {
    unsafe { source::reovim_source_runtime_vim_lua(name, flags) }
}
#[unsafe(export_name = "sourcing_a_script")]
pub unsafe extern "C" fn c_sourcing_a_script(eap: *mut Exarg) -> i32 {
    unsafe { lines::reovim_sourcing_a_script(eap) }
}
#[unsafe(export_name = "stacktrace_create")]
pub unsafe extern "C" fn c_stacktrace_create() -> *mut List {
    unsafe { super::reovim_stacktrace_create() }
}
#[unsafe(export_name = "update_runtime_search_path_thread")]
pub unsafe extern "C" fn c_update_runtime_search_path_thread(force: bool) {
    unsafe { cache::reovim_update_runtime_search_path_thread(force) }
}
