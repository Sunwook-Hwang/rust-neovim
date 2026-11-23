//! Retired `help.c` (REOVIM_RUST_CORE): its eleven C entry points, the
//! `reovim_help_host` table (still named by the C tables of ex_cmds.c and quickfix.c), the
//! `reovim_help_offsets` / `reovim_help_ids` arrays and the `static` callbacks the table
//! named now live here. Every scalar host field is the value of the original C initializer
//! and every pointer names the same object or function (checked by
//! `tests/misc2_retired_help_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::{
    HelpHost, reovim_ex_help, reovim_ex_helpclose, reovim_ex_helptags, reovim_help_cleanup,
    reovim_help_find_tags, reovim_help_heuristic, reovim_help_language,
    reovim_help_local_additions, reovim_help_prepare_buffer,
};
use crate::api::incoming::{reovim_api_direct_api_clear_error, reovim_api_direct_api_free_object};
use crate::command::{
    navigation::NavigationHost,
    ranges::{Exarg, RangeHost},
    services::{ServiceHost, reovim_do_cmdline_cmd},
};
use crate::decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
use crate::garray::{ArrayHost, string_len};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    mem::{self, MaybeUninit, align_of, size_of},
    ptr,
};

// C functions and globals the table names. `emsg`, `os_isdir`, `win_close`, `set_buflisted`
// and `do_ecmd` are declared as the other modules of the crate declare them (no new
// `clashing_extern_declarations` warnings) and cast to the field type in the table.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn FreeWild(count: i32, files: *mut *mut u8);
    fn qsort(
        base: *mut c_void,
        count: usize,
        size: usize,
        compare: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
    fn strcmp(a: *const u8, b: *const u8) -> i32;
    fn strcasecmp(a: *const u8, b: *const u8) -> i32;
    fn bt_help(buf: *mut c_void) -> bool;
    fn os_fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    fn fclose(file: *mut c_void) -> i32;
    fn win_setheight(height: i32);
    fn buflist_findnr(nr: i32) -> *mut c_void;
    fn check_buf_options(buf: *mut c_void);
    fn buf_init_chartab(buf: *mut c_void, global: bool) -> i32;
    fn add_pathsep(path: *mut u8) -> bool;
    fn path_full_compare(a: *const u8, b: *const u8, checkname: bool, expandenv: bool) -> i32;
    fn vim_fgets(buf: *mut u8, size: i32, file: *mut c_void) -> bool;
    fn vim_strchr(text: *const u8, c: i32) -> *mut u8;
    fn line_breakcheck();
    fn sort_strings(files: *mut *mut u8, count: i32);
    fn fputs(text: *const u8, file: *mut c_void) -> i32;
    fn fputc(c: i32, file: *mut c_void) -> i32;
    fn os_isdir(name: *const c_char) -> bool;
    fn emsg(text: *const u8) -> bool;
    fn win_close(win: *mut u8, free_buf: bool, force: bool) -> i32;
    fn set_buflisted(on: c_int);
    fn do_ecmd(
        fnum: i32,
        ffname: *mut c_char,
        sfname: *mut c_char,
        eap: *mut c_void,
        newlnum: i32,
        flags: i32,
        oldwin: *mut u8,
    ) -> i32;
    fn semsg(format: *const u8, ...) -> bool;
    fn smsg(highlight: i32, format: *const u8, ...) -> i32;
    fn vim_snprintf(out: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn set_option_direct(option: i32, value: OptVal, flags: i32, sid: i32);
    fn ExpandInit(xp: *mut c_void);
    fn ExpandOne(xp: *mut c_void, text: *mut u8, orig: *mut u8, options: i32, mode: i32)
    -> *mut u8;
    fn nlua_exec(
        script: ApiString,
        name: *const u8,
        args: ApiArray,
        mode: i32,
        arena: *mut c_void,
        err: *mut ApiError,
    ) -> ApiObject;
    static reovim_ex_range_host: RangeHost;
    static reovim_ex_navigation_host: NavigationHost;
    static reovim_ex_service_host: ServiceHost;
    static reovim_array_host: ArrayHost;
    static mut IObuff: u8;
    static mut NameBuff: u8;
    static p_hlg: *mut u8;
    static p_rtp: *mut u8;
    static p_hf: *mut u8;
    static mut KeyTyped: bool;
    static mut restart_edit: i32;
    /// `cmdmod_T`; the table names `cmod_flags`, `cmod_split` and `cmod_tab`.
    static cmdmod: u8;
    static p_sb: i32;
    static Columns: i32;
    static p_hh: i64;
    static got_int: bool;
    static e_noident: u8;
    static e_fnametoolong: u8;
}
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn emsg_multiline(text: *const u8, kind: *const u8, hl_id: i32, multiline: bool) -> bool;
    fn find_tags(
        pat: *mut u8,
        count: *mut i32,
        matches: *mut *mut *mut u8,
        flags: i32,
        mincount: i32,
        buf_ffname: *mut u8,
    ) -> i32;
    fn win_split(size: i32, flags: i32) -> i32;
    fn do_tag(tag: *mut u8, kind: i32, count: i32, forceit: i32, verbose: bool);
    fn wipe_buffer(buf: *mut c_void, aucmd: bool);
    fn gen_expand_wildcards(
        count: i32,
        patterns: *mut *mut u8,
        num_file: *mut i32,
        files: *mut *mut *mut u8,
        flags: i32,
    ) -> i32;
    fn do_in_path(
        path: *mut u8,
        prefix: *const u8,
        name: *const u8,
        flags: i32,
        callback: unsafe extern "C-unwind" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool,
        cookie: *mut c_void,
    ) -> i32;
}

/// `IOSIZE` and `MAXPATHL`.
const IOSIZE: usize = 1025;
const MAXPATHL: usize = 4096;
/// `HLF_E` (highlight_defs.h).
const HLF_E: i32 = 6;
/// `kOptValTypeString` (option_defs.h).
const OPT_VAL_STRING: i32 = 2;
/// `kObjectTypeString` (api/private/defs.h).
const OBJECT_STRING: i32 = 4;
/// `kRetObject` and `kRetNilBool` (lua/executor.h).
const RET_OBJECT: i32 = 0;
const RET_NIL_BOOL: i32 = 1;
/// `offsetof(cmdmod_T, cmod_flags / cmod_split / cmod_tab)`.
const CMOD_FLAGS: usize = 0;
const CMOD_SPLIT: usize = 4;
const CMOD_TAB: usize = 8;
/// `offsetof(expand_T, xp_context)` and `sizeof(expand_T)`; the expand-directory callback
/// keeps one `expand_T` on the stack.
const XP_CONTEXT: usize = 8;
const EXPAND_SIZE: usize = 392;

/// `OptVal` holding a `String` (`CSTR_AS_OPTVAL`).
#[repr(C)]
struct OptVal {
    kind: i32,
    data: ApiString,
}

/// `expand_T` (392 bytes, pointer aligned).
#[repr(C, align(8))]
struct Expand([u8; EXPAND_SIZE]);
const _: () = assert!(size_of::<Expand>() == EXPAND_SIZE);

// File-scope data of the retired file.

/// `static const size_t reovim_help_offsets[]`: `win_T` / `buf_T` offsets of `w_buffer`,
/// `w_config.hide`, `w_config.focusable`, `b_nwindows`, `w_width`, `w_height`,
/// `w_alt_fnum`, `0`, `b_help`, `b_p_isk`, `b_p_ts`, `w_p_list`, `b_p_ma`, `b_p_bin`,
/// `w_p_nu`, `w_p_rnu`, `w_p_scb`, `w_p_crb`, `w_p_arab`, `w_p_rl`, `w_p_fen`, `w_p_diff`,
/// `w_p_spell`.
static reovim_help_offsets: [usize; 23] = [
    8, 10894, 10473, 136, 444, 420, 768, 0, 11170, 10448, 10696, 948, 10584, 10136, 952, 956, 1096,
    1136, 808, 1008, 856, 824, 1036,
];
/// `static const int reovim_help_ids[]`: `TAG_HELP|TAG_REGEXP|TAG_NAMES|TAG_VERBOSE|
/// TAG_NO_TAGFUNC`, `TAG_KEEP_LANG`, `TAG_MANY`, `kOptBuftype`, `kOptIskeyword`,
/// `kOptFoldmethod`, `OPT_LOCAL`, `WSP_HELP`, `WSP_BOT`, `WSP_TOP`, `ECMD_LASTL`,
/// `ECMD_HIDE|ECMD_SET_HELP`, `CMOD_KEEPALT`, `DT_HELP`, `EW_FILE|EW_SILENT`, `kEqualFiles`,
/// `DIP_ALL|DIP_DIR`, `EXPAND_DIRECTORIES`, `WILD_LIST_NOTFOUND|WILD_SILENT`,
/// `WILD_EXPAND_FREE`.
static reovim_help_ids: [i32; 20] = [
    295, 128, 300, 29, 154, 109, 2, 32, 16, 8, 0, 3, 256, 8, 34, 1, 3, 3, 65, 2,
];

fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

unsafe fn borrowed(text: *const u8) -> ApiString {
    ApiString {
        data: text.cast_mut(),
        size: unsafe { string_len(text) },
    }
}

// `static` C callbacks of the retired file, ported one to one. `reovim_help_case_compare`
// only called `STRICMP` (`strcasecmp`), so the table names `strcasecmp`.

/// `reovim_help_lua`: run one of the three `vim._core.help` functions.
unsafe extern "C-unwind" fn reovim_help_native_lua(
    kind: i32,
    subject: *const u8,
    error: *mut ApiError,
) -> ApiObject {
    unsafe {
        let empty = ApiArray {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if kind == 1 {
            let mut item = ApiObject {
                kind: OBJECT_STRING,
                data: ApiData {
                    string: borrowed(subject),
                },
            };
            let args = ApiArray {
                size: 1,
                capacity: 1,
                items: &raw mut item,
            };
            return nlua_exec(
                borrowed(s(c"return require'vim._core.help'.escape_subject(...)")),
                ptr::null(),
                args,
                RET_OBJECT,
                ptr::null_mut(),
                error,
            );
        }
        if kind == 0 {
            return nlua_exec(
                borrowed(s(c"return require'vim._core.help'.resolve_tag()")),
                ptr::null(),
                empty,
                RET_OBJECT,
                ptr::null_mut(),
                error,
            );
        }
        nlua_exec(
            borrowed(s(c"return require'vim._core.help'.local_additions()")),
            ptr::null(),
            empty,
            RET_NIL_BOOL,
            ptr::null_mut(),
            error,
        )
    }
}

/// `reovim_help_error`: report one of the help errors (`_()` is the identity in this build).
unsafe extern "C-unwind" fn reovim_help_native_error(
    kind: i32,
    a: *const u8,
    b: *const u8,
    _c: *const u8,
) {
    unsafe {
        match kind {
            0 => {
                emsg_multiline(a, s(c"lua_error"), HLF_E, true);
            }
            1 => {
                emsg(&raw const e_noident);
            }
            2 => {
                semsg(s(c"E661: No '%s' help for %s"), a, b);
            }
            3 => {
                semsg(s(c"E149: No help for %s"), b);
            }
            4 => {
                smsg(0, s(c"Help file \"%s\" not found"), a);
            }
            5 => {
                emsg(&raw const e_fnametoolong);
            }
            6 => {
                semsg(s(c"E151: No match: %s"), a);
            }
            7 => {
                semsg(s(c"E152: Cannot open %s for writing"), a);
            }
            8 => {
                semsg(s(c"E153: Unable to open %s for reading"), a);
            }
            9 => {
                emsg(a);
            }
            _ => {
                semsg(s(c"E150: Not a directory: %s"), a);
            }
        }
    }
}

/// `reovim_help_set_option`: `set_option_direct(index, CSTR_AS_OPTVAL(value), flags, sid)`.
unsafe extern "C-unwind" fn reovim_help_native_set_option(
    index: i32,
    value: *const u8,
    flags: i32,
    sid: i32,
) {
    unsafe {
        set_option_direct(
            index,
            OptVal {
                kind: OPT_VAL_STRING,
                data: borrowed(value),
            },
            flags,
            sid,
        )
    }
}

/// `reovim_help_duplicate`: format the E154 message into `out`.
unsafe extern "C-unwind" fn reovim_help_native_duplicate(
    out: *mut u8,
    size: usize,
    tag: *const u8,
    dir: *const u8,
    file: *const u8,
) {
    unsafe {
        vim_snprintf(
            out,
            size,
            s(c"E154: Duplicate tag \"%s\" in file %s/%s"),
            tag,
            dir,
            file,
        );
    }
}

/// `reovim_help_expand_directory`: expand `arg` with a fresh `expand_T` of `context`.
unsafe extern "C-unwind" fn reovim_help_native_expand_directory(
    arg: *mut u8,
    context: i32,
    flags: i32,
    mode: i32,
) -> *mut u8 {
    let mut xp = MaybeUninit::<Expand>::uninit();
    unsafe {
        let xp = xp.as_mut_ptr().cast::<c_void>();
        ExpandInit(xp);
        *xp.cast::<u8>().add(XP_CONTEXT).cast::<i32>() = context;
        ExpandOne(xp, arg, ptr::null_mut(), flags, mode)
    }
}

/// A callback or data address; immutable and process-lifetime.
#[repr(transparent)]
pub struct Address(*const ());
// SAFETY: the addresses are immutable.
unsafe impl Sync for Address {}
/// The ported static callbacks, in this order, for the test: `lua`, `error`, `set_option`,
/// `duplicate`, `expand_directory`.
#[unsafe(no_mangle)]
pub static reovim_help_native_callbacks: [Address; 5] = [
    Address(reovim_help_native_lua as *const ()),
    Address(reovim_help_native_error as *const ()),
    Address(reovim_help_native_set_option as *const ()),
    Address(reovim_help_native_duplicate as *const ()),
    Address(reovim_help_native_expand_directory as *const ()),
];
/// The file-scope arrays, in this order, for the test: `reovim_help_offsets`,
/// `reovim_help_ids`.
#[unsafe(no_mangle)]
pub static reovim_help_native_state: [Address; 2] = [
    Address((&raw const reovim_help_offsets).cast()),
    Address((&raw const reovim_help_ids).cast()),
];
/// The constants the ported callbacks use, in this order, for the test: `IOSIZE`,
/// `MAXPATHL`, `HLF_E`, `kOptValTypeString`, `kObjectTypeString`, `kRetObject`,
/// `kRetNilBool`, the `cmdmod_T` offsets of `cmod_flags`, `cmod_split`, `cmod_tab`,
/// `offsetof(expand_T, xp_context)`, size and alignment of `expand_T`, size and data
/// offset of `OptVal`.
#[unsafe(no_mangle)]
pub static reovim_help_native_constants: [usize; 15] = [
    IOSIZE,
    MAXPATHL,
    HLF_E as usize,
    OPT_VAL_STRING as usize,
    OBJECT_STRING as usize,
    RET_OBJECT as usize,
    RET_NIL_BOOL as usize,
    CMOD_FLAGS,
    CMOD_SPLIT,
    CMOD_TAB,
    XP_CONTEXT,
    size_of::<Expand>(),
    align_of::<Expand>(),
    size_of::<OptVal>(),
    core::mem::offset_of!(OptVal, data),
];

// SAFETY: the table is immutable; its pointers name process-lifetime objects.
unsafe impl Sync for HelpHost {}

#[unsafe(no_mangle)]
pub static reovim_help_host: HelpHost = HelpHost {
    range: &raw const reovim_ex_range_host,
    navigation: &raw const reovim_ex_navigation_host,
    services: &raw const reovim_ex_service_host,
    array: &raw const reovim_array_host,
    offsets: (&raw const reovim_help_offsets).cast(),
    ids: (&raw const reovim_help_ids).cast(),
    io: &raw mut IObuff,
    io_size: IOSIZE,
    name: &raw mut NameBuff,
    path_size: MAXPATHL,
    language: &raw const p_hlg,
    runtime: &raw const p_rtp,
    helpfile: &raw const p_hf,
    key_typed: &raw mut KeyTyped,
    restart: &raw mut restart_edit,
    modifier_tab: (&raw const cmdmod).wrapping_byte_add(CMOD_TAB).cast(),
    modifier_split: (&raw const cmdmod).wrapping_byte_add(CMOD_SPLIT).cast(),
    modifier_flags: (&raw const cmdmod).wrapping_byte_add(CMOD_FLAGS).cast(),
    split_below: &raw const p_sb,
    columns: &raw const Columns,
    height: &raw const p_hh,
    interrupted: &raw const got_int,
    lua: reovim_help_native_lua,
    // SAFETY (both casts): the Rust API callbacks do not unwind; the fields use the C ABI.
    free_object: unsafe {
        mem::transmute::<unsafe extern "C-unwind" fn(ApiObject), unsafe extern "C" fn(ApiObject)>(
            reovim_api_direct_api_free_object,
        )
    },
    clear_error: unsafe {
        mem::transmute::<
            unsafe extern "C-unwind" fn(*mut ApiError),
            unsafe extern "C" fn(*mut ApiError),
        >(reovim_api_direct_api_clear_error)
    },
    error: reovim_help_native_error,
    find_tags,
    free_wild: FreeWild,
    qsort,
    compare: strcmp,
    case_compare: strcasecmp,
    is_help: bt_help,
    open: os_fopen,
    close: fclose,
    split: win_split,
    set_height: win_setheight,
    // SAFETY (all four casts): same C function, ABI-compatible parameter types; the
    // unwind ABI matches the field (the C functions do not unwind).
    edit: unsafe {
        mem::transmute::<
            unsafe extern "C" fn(
                i32,
                *mut c_char,
                *mut c_char,
                *mut c_void,
                i32,
                i32,
                *mut u8,
            ) -> i32,
            unsafe extern "C-unwind" fn(
                i32,
                *mut u8,
                *mut u8,
                *mut u8,
                i32,
                i32,
                *mut c_void,
            ) -> i32,
        >(do_ecmd)
    },
    tag: do_tag,
    find_buffer: buflist_findnr,
    wipe: wipe_buffer,
    close_window: unsafe {
        mem::transmute::<
            unsafe extern "C" fn(*mut u8, bool, bool) -> i32,
            unsafe extern "C-unwind" fn(*mut c_void, bool, bool) -> i32,
        >(win_close)
    },
    set_option: reovim_help_native_set_option,
    check_options: check_buf_options,
    chartab: buf_init_chartab,
    listed: unsafe {
        mem::transmute::<unsafe extern "C" fn(c_int), unsafe extern "C-unwind" fn(i32)>(
            set_buflisted,
        )
    },
    pathsep: add_pathsep,
    expand_wildcards: gen_expand_wildcards,
    same_file: path_full_compare,
    gets: vim_fgets,
    character: vim_strchr,
    breakcheck: line_breakcheck,
    sort_strings,
    puts: fputs,
    putc: fputc,
    duplicate: reovim_help_native_duplicate,
    is_directory: unsafe {
        mem::transmute::<
            unsafe extern "C" fn(*const c_char) -> bool,
            unsafe extern "C" fn(*const u8) -> bool,
        >(os_isdir)
    },
    expand_directory: reovim_help_native_expand_directory,
    in_path: do_in_path,
};

// C entry points of the retired file; each calls the Rust kernel with the table above.

/// `void ex_help(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_help(eap: *mut Exarg) {
    unsafe { reovim_ex_help(eap, &raw const reovim_help_host) }
}
/// `void ex_helpclose(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_helpclose(eap: *mut Exarg) {
    unsafe { reovim_ex_helpclose(eap, &raw const reovim_help_host) }
}
/// `char *check_help_lang(char *arg)`
///
/// # Safety
/// `arg` is a writable NUL-terminated subject.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_help_lang(arg: *mut u8) -> *mut u8 {
    unsafe { reovim_help_language(arg) }
}
/// `int help_heuristic(char *matched_string, int offset, bool wrong_case)`
///
/// # Safety
/// `matched_string` is NUL-terminated and `offset` lies inside it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn help_heuristic(matched_string: *mut u8, offset: i32, wrong: bool) -> i32 {
    unsafe { reovim_help_heuristic(matched_string, offset, wrong) }
}
/// `int find_help_tags(const char *arg, int *num_matches, char ***matches, bool keep_lang)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn find_help_tags(
    arg: *const u8,
    num_matches: *mut i32,
    matches: *mut *mut *mut u8,
    keep_lang: bool,
) -> i32 {
    unsafe {
        reovim_help_find_tags(
            arg,
            num_matches,
            matches,
            keep_lang,
            &raw const reovim_help_host,
        )
    }
}
/// `void cleanup_help_tags(int num_file, char **file)`
///
/// # Safety
/// `file` holds `num_file` allocated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cleanup_help_tags(num_file: i32, file: *mut *mut u8) {
    unsafe { reovim_help_cleanup(num_file, file, &raw const reovim_help_host) }
}
/// `void prepare_help_buffer(void)`
///
/// # Safety
/// Runs on the editor thread with a current buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn prepare_help_buffer() {
    unsafe { reovim_help_prepare_buffer(&raw const reovim_help_host) }
}
/// `void get_local_additions(void)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_local_additions() {
    unsafe { reovim_help_local_additions(&raw const reovim_help_host) }
}
/// `void ex_exusage(exarg_T *eap)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_exusage(_eap: *mut Exarg) {
    unsafe {
        reovim_do_cmdline_cmd(s(c"help ex-cmd-index"), &raw const reovim_ex_service_host);
    }
}
/// `void ex_viusage(exarg_T *eap)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_viusage(_eap: *mut Exarg) {
    unsafe {
        reovim_do_cmdline_cmd(s(c"help normal-index"), &raw const reovim_ex_service_host);
    }
}
/// `void ex_helptags(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_helptags(eap: *mut Exarg) {
    unsafe { reovim_ex_helptags(eap, &raw const reovim_help_host) }
}
