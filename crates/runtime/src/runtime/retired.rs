//! Direct C entry points, globals (`exestack`, `script_items`), and host structs for retired `runtime.c`.
use super::{Fields as StackFields, IOBUFF, NAMEBUFF, cache, complete, script_info, source};
use crate::upcalls_l6_api::reovim_upcall_l6a_api_clear_error as api_clear_error;
use crate::{
    decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString},
    environment::expand::expand_env,
    message::retired::msg::{verbose_enter, verbose_leave},
    message::{FormatArg, emsg, semsg_fmt, smsg_fmt},
    upcalls::nlua_exec,
    value::Value,
    value::abi_types::{Exarg, ScriptContext},
    value::expr_types::StackEntry,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::{AtomicI32, Ordering},
};

#[cfg(target_os = "macos")]
pub(super) const MAXPATHL: usize = 1024;
#[cfg(all(unix, not(target_os = "macos")))]
pub(super) const MAXPATHL: usize = 4096;
#[cfg(windows)]
pub(super) const MAXPATHL: usize = 1024;

pub(super) const IOBUFF_SIZE: usize = 1025;
pub(super) const NAMEBUFF_SIZE: usize = 4096;
pub(super) use crate::options::ids::K_OPT_RUNTIMEPATH;
pub(super) const EVENT_SOURCECMD: i32 = 103;
pub(super) const EVENT_SOURCEPOST: i32 = 104;
pub(super) const EVENT_SOURCEPRE: i32 = 105;
const EXPAND_RUNTIME: i32 = 51;
const EXPAND_XP_PATTERN_OFF: usize = 0;
const EXPAND_XP_CONTEXT_OFF: usize = 8;

const UFUNC_UF_SCRIPT_CTX_OFF: usize = 184;
const UFUNC_UF_NAME_EXP_OFF: usize = 224;
const UFUNC_UF_NAMELEN_OFF: usize = 232;
const UFUNC_UF_NAME_OFF: usize = 240;
const AUTOPATCMD_SCRIPT_CTX_OFF: usize = 64;

pub(super) const SCRIPTITEM_SIZE: usize = 128;
pub(super) const SCRIPTITEM_SN_VARS_OFF: usize = 0;
const SCRIPTITEM_SN_NAME_OFF: usize = 8;
pub(super) const SCRIPTITEM_SN_LUA_OFF: usize = 16;
pub(super) const SCRIPTITEM_SN_PROF_ON_OFF: usize = 17;
pub(super) const SCRIPTITEM_SN_PR_FORCE_OFF: usize = 18;
pub(super) const SCRIPTITEM_SN_PR_COUNT_OFF: usize = 36;
pub(super) const SCRIPTITEM_SN_PR_TOTAL_OFF: usize = 40;
pub(super) const SCRIPTITEM_SN_PR_SELF_OFF: usize = 48;
pub(super) const SCRIPTITEM_SN_PR_START_OFF: usize = 56;
pub(super) const SCRIPTITEM_SN_PR_CHILDREN_OFF: usize = 64;
pub(super) const SCRIPTITEM_SN_PRL_GA_OFF: usize = 72;
pub(super) const SCRIPTVAR_SV_DICT_OFF: usize = 24;

#[cfg(unix)]
pub(super) const OPEN_FLAGS: i32 = 0; // O_RDONLY
#[cfg(windows)]
pub(super) const OPEN_FLAGS: i32 = 0x8080; // O_RDONLY | O_BINARY | O_NOINHERIT

pub use crate::value::abi_types::{exestack, script_items};

static LAST_CURRENT_SID_SEQ: AtomicI32 = AtomicI32::new(0);
static RUNTIME_EXPAND_FLAGS: AtomicI32 = AtomicI32::new(0);

#[inline(always)]
fn read_global<T: Copy, const N: usize>(
    cell: &reovim_base::SyncCell<reovim_base::globals_retired::Align8<N>>,
) -> T {
    const { assert!(size_of::<T>() <= N && align_of::<T>() <= 8) };
    // SAFETY: Retired editor globals are aligned to 8 bytes and exclusively accessed on the main thread.
    unsafe { *cell.get().cast::<T>() }
}

#[inline(always)]
fn write_global<T: Copy, const N: usize>(
    cell: &reovim_base::SyncCell<reovim_base::globals_retired::Align8<N>>,
    val: T,
) {
    const { assert!(size_of::<T>() <= N && align_of::<T>() <= 8) };
    // SAFETY: Retired editor globals are aligned to 8 bytes and exclusively mutated on the main thread.
    unsafe {
        *cell.get().cast::<T>() = val;
    }
}

#[inline]
fn with_cstr_global<R>(
    cell: &reovim_base::SyncCell<reovim_base::globals_retired::Align8<8>>,
    f: impl FnOnce(&CStr) -> R,
) -> R {
    let ptr: *const u8 = read_global(cell);
    let cstr = if ptr.is_null() {
        c""
    } else {
        // SAFETY: String option pointers in `globals_retired` point to live NUL-terminated strings.
        unsafe { CStr::from_ptr(ptr.cast()) }
    };
    f(cstr)
}

#[inline]
pub(super) fn verbose_level() -> i64 {
    read_global(&crate::startup::globals_retired::p_verbose)
}

#[inline]
pub(super) fn got_int() -> bool {
    read_global(&crate::startup::globals_retired::got_int)
}

#[inline]
pub(super) fn ignore_case_file() -> bool {
    read_global::<i32, _>(&crate::startup::globals_retired::p_fic) != 0
}

#[inline]
pub(super) fn ignore_case_pattern() -> bool {
    read_global::<i32, _>(&crate::startup::globals_retired::p_ic) != 0
}

#[inline]
pub(super) fn load_plugins() -> bool {
    read_global::<i32, _>(&crate::startup::globals_retired::p_lpl) != 0
}

#[inline]
pub(super) fn time_fd_active() -> bool {
    !read_global::<*mut c_void, _>(&crate::startup::globals_retired::time_fd).is_null()
}

#[inline]
pub(super) fn current_sctx() -> ScriptContext {
    read_global(&crate::startup::globals_retired::current_sctx)
}

#[inline]
pub(super) fn set_current_sctx(ctx: ScriptContext) {
    write_global(&crate::startup::globals_retired::current_sctx, ctx);
}

#[inline]
pub(super) fn wildignore_is_empty() -> bool {
    with_cstr_global(&crate::startup::globals_retired::p_wig, CStr::is_empty)
}

#[inline]
pub(super) fn cpo_has_c() -> bool {
    with_cstr_global(&crate::startup::globals_retired::p_cpo, |s| {
        s.to_bytes().contains(&b'C')
    })
}

#[inline]
pub(super) fn with_rtp<R>(f: impl FnOnce(&CStr) -> R) -> R {
    with_cstr_global(&crate::startup::globals_retired::p_rtp, f)
}

#[inline]
pub(super) fn with_pp<R>(f: impl FnOnce(&CStr) -> R) -> R {
    with_cstr_global(&crate::startup::globals_retired::p_pp, f)
}

#[inline]
pub(super) fn rtp_cstring() -> std::ffi::CString {
    with_rtp(CStr::to_owned)
}

#[inline]
pub(super) fn rtp_ptr() -> *const u8 {
    read_global(&crate::startup::globals_retired::p_rtp)
}

#[inline]
pub(super) fn pp_ptr() -> *const u8 {
    read_global(&crate::startup::globals_retired::p_pp)
}

#[inline]
pub(super) fn enc_ptr() -> *mut u8 {
    read_global(&crate::startup::globals_retired::p_enc)
}

#[cfg(windows)]
#[inline]
pub(super) fn ffs_is_empty() -> bool {
    with_cstr_global(&crate::startup::globals_retired::p_ffs, CStr::is_empty)
}

#[inline]
pub(super) fn next_current_sid_seq() -> i32 {
    LAST_CURRENT_SID_SEQ.fetch_add(1, Ordering::Relaxed) + 1
}

pub(super) fn source_command_error(kind: i32, filename: Option<&CStr>) {
    // SAFETY: Caller invokes on the main thread; `filename` is valid when `kind == 2`.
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
                    &[FormatArg::Str(
                        filename.map_or(ptr::null(), |s| s.as_ptr().cast()),
                    )],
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

pub(super) fn expand_script_name(name: &CStr) {
    // SAFETY: `name` is a valid `CStr` and `NAMEBUFF` holds at least `MAXPATHL` bytes.
    unsafe {
        expand_env(name.as_ptr().cast(), NAMEBUFF, MAXPATHL as i32);
    }
}

pub(super) fn script_id_error(value: Option<&CStr>) {
    // SAFETY: Main-thread error reporting with an optional `CStr` value.
    unsafe {
        match value {
            None => {
                let _ = emsg(c"E474: Invalid argument".as_ptr().cast());
            }
            Some(value) => {
                semsg_fmt(
                    c"E475: Invalid value for argument %s: %s".as_ptr().cast(),
                    &[
                        FormatArg::Str(c"sid".as_ptr().cast()),
                        FormatArg::Str(value.as_ptr().cast()),
                    ],
                );
            }
        }
    }
}

pub(super) fn script_message(index: i32) -> *mut u8 {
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

pub(super) fn runtime_path_message(
    kind: i32,
    first: Option<&CStr>,
    second: Option<&CStr>,
    third: Option<&CStr>,
) {
    let raw = |s: Option<&CStr>| s.map_or(ptr::null(), |c| c.as_ptr().cast());
    // SAFETY: All `CStr` arguments are NUL-terminated and message formatting runs on the main thread.
    unsafe {
        if kind == 3 {
            let label = first.unwrap_or(c"runtime path");
            semsg_fmt(
                c"E919: Directory not found in '%s': \"%s\"".as_ptr().cast(),
                &[
                    FormatArg::Str(label.as_ptr().cast()),
                    FormatArg::Str(raw(second)),
                ],
            );
            return;
        }
        verbose_enter();
        match kind {
            0 => {
                if second.is_some_and(|s| !s.is_empty()) {
                    smsg_fmt(
                        0,
                        c"Searching for \"%s\" under \"%s\" in \"%s\""
                            .as_ptr()
                            .cast(),
                        &[
                            FormatArg::Str(raw(first)),
                            FormatArg::Str(raw(second)),
                            FormatArg::Str(raw(third)),
                        ],
                    );
                } else {
                    smsg_fmt(
                        0,
                        c"Searching for \"%s\" in \"%s\"".as_ptr().cast(),
                        &[FormatArg::Str(raw(first)), FormatArg::Str(raw(third))],
                    );
                }
            }
            1 => {
                smsg_fmt(
                    0,
                    c"Searching for \"%s\" in runtime path".as_ptr().cast(),
                    &[FormatArg::Str(raw(first))],
                );
            }
            2 => {
                smsg_fmt(
                    0,
                    c"Searching for \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(raw(first))],
                );
            }
            4 => {
                smsg_fmt(
                    0,
                    c"not found in '%s': \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(raw(first)), FormatArg::Str(raw(second))],
                );
            }
            5 => {
                smsg_fmt(
                    0,
                    c"not found in runtime path: \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(raw(second))],
                );
            }
            _ => {}
        }
        verbose_leave();
    }
}

pub(super) fn source_range_is_lua(e: &Exarg) -> bool {
    // SAFETY: `curbuf` is valid on the main thread and `nlua_exec` / `api_clear_error` run on the main thread.
    unsafe {
        let handle = crate::value::window::host::curbuf_live()
            .expect("live curbuf")
            .read(reovim_base::typed_refs::buf::NUMBER);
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

pub(super) fn exestack_top(set_line: Option<i32>) -> Option<(i32, *const u8)> {
    // SAFETY: Main-thread access to the top `StackEntry` in global `exestack`.
    unsafe {
        let len = (*exestack.get()).len;
        if len <= 0 || (*exestack.get()).data.is_null() {
            return None;
        }
        let entries = core::slice::from_raw_parts_mut(
            (*exestack.get()).data.cast::<StackEntry>(),
            len as usize,
        );
        let top = entries.last_mut()?;
        if let Some(line) = set_line {
            top.line = line;
        }
        Some((top.line, top.name.cast_const()))
    }
}

fn sourcing_top() -> (*const u8, i64) {
    exestack_top(None).map_or((ptr::null(), 0), |(line, name)| (name, i64::from(line)))
}

pub(super) fn source_message(kind: i32, name: Option<&CStr>) {
    let raw_name = name.map_or(ptr::null(), |s| s.as_ptr().cast());
    // SAFETY: `raw_name` is null or a valid NUL-terminated `CStr`, and `sourcing_top()` returns a valid pointer on the main thread.
    unsafe {
        let (sname, slnum) = sourcing_top();
        match kind {
            0 => {
                smsg_fmt(
                    0,
                    c"Cannot source a directory: \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(raw_name)],
                );
            }
            1 => {
                if sname.is_null() {
                    smsg_fmt(
                        0,
                        c"could not source \"%s\"".as_ptr().cast(),
                        &[FormatArg::Str(raw_name)],
                    );
                } else {
                    smsg_fmt(
                        0,
                        c"line %llu: could not source \"%s\"".as_ptr().cast(),
                        &[FormatArg::Unsigned(slnum as u64), FormatArg::Str(raw_name)],
                    );
                }
            }
            2 => {
                if sname.is_null() {
                    smsg_fmt(
                        0,
                        c"sourcing \"%s\"".as_ptr().cast(),
                        &[FormatArg::Str(raw_name)],
                    );
                } else {
                    smsg_fmt(
                        0,
                        c"line %llu: sourcing \"%s\"".as_ptr().cast(),
                        &[FormatArg::Unsigned(slnum as u64), FormatArg::Str(raw_name)],
                    );
                }
            }
            3 => {
                smsg_fmt(
                    0,
                    c"finished sourcing %s".as_ptr().cast(),
                    &[FormatArg::Str(raw_name)],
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

pub(super) fn source_time_message(name: Option<&CStr>, start: &mut u64) {
    let s = name.map_or(&[][..], CStr::to_bytes);
    let prefix = b"sourcing ";
    // SAFETY: `IOBUFF` has `IOBUFF_SIZE` bytes and is only mutated on the main thread.
    unsafe {
        let io = core::slice::from_raw_parts_mut(IOBUFF, IOBUFF_SIZE);
        let p_len = prefix.len().min(IOBUFF_SIZE - 1);
        io[..p_len].copy_from_slice(&prefix[..p_len]);
        let n_len = s.len().min(IOBUFF_SIZE - 1 - p_len);
        io[p_len..p_len + n_len].copy_from_slice(&s[..n_len]);
        io[p_len + n_len] = 0;
        crate::upcalls_features::reovim_upcall_feat_prof_time_msg(
            IOBUFF.cast_const(),
            ptr::from_mut(start).cast(),
        );
    }
}

static STACK_FIELDS: StackFields = StackFields {
    name: UFUNC_UF_NAME_OFF,
    expanded: UFUNC_UF_NAME_EXP_OFF,
    name_length: UFUNC_UF_NAMELEN_OFF,
    function_context: UFUNC_UF_SCRIPT_CTX_OFF,
    autocmd_context: AUTOPATCMD_SCRIPT_CTX_OFF,
    script_name: SCRIPTITEM_SN_NAME_OFF,
};

pub(super) fn stack_fields() -> &'static StackFields {
    &STACK_FIELDS
}

#[unsafe(export_name = "did_set_runtimepackpath")]
pub unsafe extern "C" fn c_did_set_runtimepackpath(_args: *mut c_void) -> *const u8 {
    cache::reovim_did_set_runtimepackpath()
}

pub(crate) fn expand_runtime_cmd(
    pat: *mut u8,
    num_matches: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    // SAFETY: Main-thread completion call with valid pattern and output pointers.
    unsafe {
        complete::reovim_expand_runtime_cmd(
            CStr::from_ptr(pat.cast()),
            RUNTIME_EXPAND_FLAGS.load(Ordering::Relaxed),
            &mut *num_matches,
            &mut *matches,
        )
    }
}

pub(crate) fn f_getscriptinfo(argvars: *const Value, rettv: *mut Value) {
    // SAFETY: Builtin function entry point with valid `argvars` and `rettv`.
    unsafe { script_info::reovim_f_getscriptinfo(&*argvars, &mut *rettv) }
}

pub(crate) fn f_getstacktrace(rettv: *mut Value) {
    // SAFETY: Builtin function entry point with valid `rettv`.
    unsafe { super::reovim_f_getstacktrace(&mut *rettv) }
}

#[unsafe(export_name = "f_getscriptinfo")]
pub unsafe extern "C-unwind" fn c_f_getscriptinfo(
    argvars: *const Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    f_getscriptinfo(argvars, rettv);
}

#[unsafe(export_name = "f_getstacktrace")]
pub unsafe extern "C" fn c_f_getstacktrace(
    _argvars: *const Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    f_getstacktrace(rettv);
}

pub(crate) fn set_context_in_runtime_cmd(xp: *mut c_void, arg: *const u8) {
    // SAFETY: `xp` points to a valid `expand_T` struct and `arg` is a NUL-terminated C string.
    unsafe {
        let xp_context = &mut *xp.byte_add(EXPAND_XP_CONTEXT_OFF).cast::<i32>();
        let xp_pattern = &mut *xp.byte_add(EXPAND_XP_PATTERN_OFF).cast::<*mut u8>();
        source::reovim_set_context_in_runtime_cmd(
            CStr::from_ptr(arg.cast()),
            &RUNTIME_EXPAND_FLAGS,
            xp_context,
            EXPAND_RUNTIME,
            xp_pattern,
        );
    }
}
