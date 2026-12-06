//! Direct C entry points, globals (`exestack`, `script_items`), and host structs for retired `runtime.c`.
use super::{
    CMDMOD, Fields as StackFields, IOBUFF, NAMEBUFF, P_ENC,
    cache::{self, Cache, SearchPath},
    commands::Commands,
    complete,
    engine::Layout as EngineLayout,
    lines::Layout as CookieLayout,
    reader::Reader,
    script_info::{self, Info as ScriptInfoHost},
    scripts::Layout as ScriptLayout,
    search::Search,
    source,
};
use crate::upcalls_l6_api::reovim_upcall_l6a_api_clear_error as api_clear_error;
use crate::{
    decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString},
    environment::expand::expand_env,
    garray::GArray,
    message::retired::msg::{verbose_enter, verbose_leave},
    message::{FormatArg, emsg, semsg_fmt, smsg_fmt},
    upcalls::nlua_exec,
    value::Value,
    value::abi_types::Exarg,
    value::expr_types::StackEntry,
};
use core::{
    ffi::c_void,
    mem::{offset_of, size_of},
    ptr,
};
use reovim_base::SyncCell;
use std::sync::OnceLock;

#[cfg(target_os = "macos")]
const MAXPATHL: usize = 1024;
#[cfg(all(unix, not(target_os = "macos")))]
const MAXPATHL: usize = 4096;
#[cfg(windows)]
const MAXPATHL: usize = 1024;

const IOBUFF_SIZE: usize = 1025;
const NAMEBUFF_SIZE: usize = 4096;
use crate::options::ids::K_OPT_RUNTIMEPATH;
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

pub use crate::value::abi_types::{exestack, script_items};

static RUNTIME_SEARCH_PATH: SyncCell<SearchPath> = SyncCell::new(SearchPath {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
});
static RUNTIME_SEARCH_PATH_THREAD: SyncCell<SearchPath> = SyncCell::new(SearchPath {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
});
static RUNTIME_SEARCH_PATH_VALID: SyncCell<bool> = SyncCell::new(false);
static RUNTIME_SEARCH_PATH_VALID_THREAD: SyncCell<bool> = SyncCell::new(false);
static RUNTIME_SEARCH_PATH_REF: SyncCell<*mut i32> = SyncCell::new(ptr::null_mut());
static RUNTIME_SEARCH_PATH_MUTEX: SyncCell<[u64; 12]> = SyncCell::new([0; 12]); // uv_mutex_t (64 bytes on macOS/Linux)
static LAST_CURRENT_SID_SEQ: SyncCell<i32> = SyncCell::new(0);
static RUNTIME_EXPAND_FLAGS: SyncCell<i32> = SyncCell::new(0);

unsafe fn source_command_error(kind: i32, filename: *const u8) {
    // SAFETY: Caller invokes on the main thread with a valid NUL-terminated `filename` when `kind == 2`.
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

unsafe fn expand_script_name(name: *const u8) {
    // SAFETY: `name` is a valid NUL-terminated C string and `NAMEBUFF` holds at least `MAXPATHL` bytes.
    unsafe {
        expand_env(name, NAMEBUFF, MAXPATHL as i32);
    }
}

unsafe fn script_id_error(value: *const u8) {
    // SAFETY: `value` is null or a valid NUL-terminated C string.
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

fn script_message(index: i32) -> *mut u8 {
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

unsafe fn runtime_path_message(kind: i32, first: *const u8, second: *const u8, third: *const u8) {
    // SAFETY: Non-null message arguments are valid NUL-terminated C strings on the main thread.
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

unsafe fn source_range_is_lua(eap: *const c_void) -> bool {
    // SAFETY: `eap` points to a valid `Exarg` and `curbuf` is valid on the main thread.
    unsafe {
        let e = &*eap.cast::<Exarg>();
        let curbuf = *crate::value::window::host::current_buf();
        let handle = *curbuf
            .byte_add(crate::value::window::BUF_NUMBER)
            .cast::<i32>();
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
        let len = (*exestack.get()).len;
        if len <= 0 || (*exestack.get()).data.is_null() {
            return (ptr::null(), 0);
        }
        let top = (*exestack.get())
            .data
            .cast::<StackEntry>()
            .add((len - 1) as usize);
        ((*top).name.cast_const(), i64::from((*top).line))
    }
}

unsafe fn source_message(kind: i32, name: *const u8) {
    // SAFETY: `name` is a valid NUL-terminated C string when `kind < 4` on the main thread.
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
                emsg((&raw const crate::startup::globals_retired::e_interr).cast());
            }
            _ => {}
        }
    }
}

unsafe fn source_time_message(name: *const u8, start: *mut u64) {
    // SAFETY: `name` is a valid NUL-terminated C string, `IOBUFF` has `IOBUFF_SIZE` bytes, and `start` is valid.
    unsafe {
        let s = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let prefix = b"sourcing ";
        let io = core::slice::from_raw_parts_mut(IOBUFF, IOBUFF_SIZE);
        let p_len = prefix.len().min(IOBUFF_SIZE - 1);
        io[..p_len].copy_from_slice(&prefix[..p_len]);
        let n_len = s.len().min(IOBUFF_SIZE - 1 - p_len);
        io[p_len..p_len + n_len].copy_from_slice(&s[..n_len]);
        io[p_len + n_len] = 0;
        crate::upcalls_features::reovim_upcall_feat_prof_time_msg(
            IOBUFF.cast_const(),
            start.cast(),
        );
    }
}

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
    main: RUNTIME_SEARCH_PATH.get(),
    thread: RUNTIME_SEARCH_PATH_THREAD.get(),
    valid: RUNTIME_SEARCH_PATH_VALID.get(),
    thread_valid: RUNTIME_SEARCH_PATH_VALID_THREAD.get(),
    reference: RUNTIME_SEARCH_PATH_REF.get(),
    mutex: RUNTIME_SEARCH_PATH_MUTEX.get().cast(),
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
    read: super::script_bytes::script_read_line,
};

pub(super) fn cookie() -> &'static CookieLayout {
    &COOKIE
}

pub(super) fn commands_host() -> &'static Commands {
    COMMANDS.get_or_init(|| Commands {
        full_name: crate::value::window::BUFFER_FULL_NAME,
        buffer_id: crate::value::window::BUF_NUMBER,
        conversion: offset_of!(SourceCookie, conv),
        io: IOBUFF,
        io_size: IOBUFF_SIZE,
        encoding: P_ENC,
        modifiers: CMDMOD.cast(),
        options_script: c"$VIMRUNTIME/scripts/optwin.lua".as_ptr().cast_mut().cast(),
        open_flags: OPEN_FLAGS,
        error: source_command_error,
    })
}

pub(super) fn stack_fields() -> &'static StackFields {
    &STACK_FIELDS
}

pub(super) fn script_info_host() -> &'static ScriptInfoHost {
    SCRIPT_INFO.get_or_init(|| ScriptInfoHost {
        variables: SCRIPTITEM_SN_VARS_OFF,
        dict: SCRIPTVAR_SV_DICT_OFF,
        file: NAMEBUFF,
        file_size: NAMEBUFF_SIZE,
        io: IOBUFF,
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
        io: IOBUFF,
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
    ENGINE.get_or_init(|| EngineLayout {
        cookie_size: size_of::<SourceCookie>(),
        conv_offset: offset_of!(SourceCookie, conv),
        ft: crate::value::window::BUFFER_FILETYPE,
        fname: crate::value::window::BUF_FNAME,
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
        sequence: LAST_CURRENT_SID_SEQ.get(),
        range_is_lua: source_range_is_lua,
        message: source_message,
        time_message: source_time_message,
    })
}

pub(super) fn reader_host() -> &'static Reader {
    &READER
}

#[unsafe(export_name = "did_set_runtimepackpath")]
pub unsafe extern "C" fn c_did_set_runtimepackpath(_args: *mut c_void) -> *const u8 {
    // SAFETY: Main-thread option callback invalidating the runtime search path cache.
    unsafe { cache::reovim_did_set_runtimepackpath() }
}

pub(crate) unsafe fn expand_runtime_cmd(
    pat: *mut u8,
    num_matches: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    // SAFETY: Main-thread completion call with valid pattern and output pointers.
    unsafe {
        complete::reovim_expand_runtime_cmd(pat, *RUNTIME_EXPAND_FLAGS.get(), num_matches, matches)
    }
}

#[unsafe(export_name = "f_getscriptinfo")]
pub unsafe extern "C-unwind" fn c_f_getscriptinfo(
    argvars: *const Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    // SAFETY: Builtin function entry point with valid `argvars` and `rettv`.
    unsafe { script_info::reovim_f_getscriptinfo(argvars, rettv) }
}

#[unsafe(export_name = "f_getstacktrace")]
pub unsafe extern "C" fn c_f_getstacktrace(
    _argvars: *const Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    // SAFETY: Builtin function entry point with valid `rettv`.
    unsafe { super::reovim_f_getstacktrace(rettv) }
}

pub(crate) unsafe fn set_context_in_runtime_cmd(xp: *mut c_void, arg: *const u8) {
    // SAFETY: `xp` points to a valid `expand_T` struct and `arg` is a NUL-terminated C string.
    unsafe {
        let xp_context = xp.byte_add(EXPAND_XP_CONTEXT_OFF).cast::<i32>();
        let xp_pattern = xp.byte_add(EXPAND_XP_PATTERN_OFF).cast::<*mut u8>();
        source::reovim_set_context_in_runtime_cmd(
            arg.cast_mut(),
            RUNTIME_EXPAND_FLAGS.get(),
            xp_context,
            EXPAND_RUNTIME,
            xp_pattern,
        );
    }
}
