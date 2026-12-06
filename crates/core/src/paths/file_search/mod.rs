//! File search contexts and the stacks and visited sets shared with Neovim.
use super::identity::FileId;
use crate::decoration::ApiString;
use reovim_base::SyncCell;

mod cd;
pub use reovim_storage::paths::file_search::{
    Context, StateCfg, cursor, find, init, iterate, state,
};

unsafe impl Sync for cd::CdCfg {}

const MAXPATHL: usize = 4096;
const VV_FNAME: i32 = 12;
const EVENT_DIRCHANGED: i32 = 44;
const EVENT_DIRCHANGEDPRE: i32 = 45;
const OPT_LOCAL: i32 = 0x02;
use crate::options::ids::{K_OPT_INCLUDEEXPR, K_OPT_PATH, K_OPT_SUFFIXESADD};
const K_BUF_OPT_INCLUDEEXPR: usize = 46;

#[cfg(unix)]
const PLATFORM_FLAGS: u32 = 1;
#[cfg(windows)]
const PLATFORM_FLAGS: u32 = 2 | 4;

#[cfg(windows)]
const PATHSEPSTR: &[u8] = b"\\\0";
#[cfg(not(windows))]
const PATHSEPSTR: &[u8] = b"/\0";

static FF_EXPAND_BUFFER: SyncCell<ApiString> = SyncCell::new(ApiString {
    data: core::ptr::null_mut(),
    size: 0,
});

#[cfg(feature = "exitfree")]
pub(crate) unsafe fn free_findfile() {
    // SAFETY: Called once at editor shutdown on the main thread to release `FF_EXPAND_BUFFER`.
    unsafe {
        crate::allocation::xfree((*FF_EXPAND_BUFFER.get()).data.cast());
        *FF_EXPAND_BUFFER.get() = ApiString {
            data: core::ptr::null_mut(),
            size: 0,
        };
    }
}

use crate::autocmd::apply_autocmds;
use crate::ffi::libc_ext::isalpha;
use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::paths::retired::{
    entry_expand_wildcards as expand_wildcards, entry_path_fnamecmp as path_fnamecmp,
    entry_path_fnamencmp as path_fnamencmp, entry_pathcmp as pathcmp,
    entry_simplify_filename as simplify_filename,
};
use crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck as os_breakcheck;
unsafe extern "C" fn get_cursor_line_ptr_c() -> *mut u8 {
    // SAFETY: Delegates to L5 get_cursor_line_ptr link-time downcall.
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_line_ptr() }
}
use crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_to_string_safe as eval_to_string_safe;
use crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str as set_vim_var_string;

unsafe extern "C-unwind" fn fs_eval_to_string_safe(
    arg: *mut u8,
    use_sandbox: bool,
    keep_script_version: bool,
) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated expression string on the main thread.
    unsafe { eval_to_string_safe(arg.cast(), use_sandbox, keep_script_version).cast() }
}

#[cfg(windows)]
use crate::startup::globals_retired::{psepc, psepcN};

use crate::options::option_retired::c_was_set_insecurely as was_set_insecurely;

unsafe extern "C-unwind" fn get_visual_text(
    cap: *mut core::ffi::c_void,
    pp: *mut *mut u8,
    lenp: *mut usize,
) -> bool {
    // SAFETY: Caller passes valid `cmdarg_T` and writable `pp`/`lenp` out-pointers.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_nm_get_visual_text(cap, pp.cast(), lenp) }
}

unsafe extern "C-unwind" fn fs_breakcheck() {
    // SAFETY: Called on the editor main thread to poll for user interrupts.
    unsafe { os_breakcheck() }
}

unsafe extern "C-unwind" fn fs_expand_env_esc(
    src: *mut u8,
    dst: *mut u8,
    dstlen: i32,
    esc: bool,
    one: bool,
    startstr: *mut u8,
) -> usize {
    // SAFETY: Caller passes valid NUL-terminated `src` and writable `dst` of `dstlen` bytes.
    unsafe {
        crate::environment::expand::reovim_expand_env_esc(src, dst, dstlen, esc, one, startstr)
    }
}

unsafe extern "C" fn fs_fileid(path: *const u8, id: *mut FileId) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated `path` and writable `FileId` pointer.
    unsafe { crate::filesystem::reovim_os_fileid(path, id.cast()) }
}

unsafe extern "C" fn fs_buffer_name() -> *mut u8 {
    // SAFETY: Called on the main thread with a valid current buffer pointer.
    unsafe {
        *(*crate::value::window::host::current_buf())
            .cast::<u8>()
            .add(crate::value::window::BUFFER_FULL_NAME)
            .cast::<*mut u8>()
    }
}

unsafe extern "C" fn fs_column() -> i32 {
    // SAFETY: Called on the main thread with a valid current window pointer.
    unsafe {
        (*(*crate::value::window::host::current_win())
            .cast::<u8>()
            .add(crate::value::window::host::win_cursor())
            .cast::<crate::value::mbyte::Position>())
        .col
    }
}

unsafe extern "C" fn fs_expr() -> *mut u8 {
    // SAFETY: Called on the main thread; `K_OPT_INCLUDEEXPR` is a string option.
    unsafe { *crate::options::option_variable(K_OPT_INCLUDEEXPR, OPT_LOCAL).cast::<*mut u8>() }
}

unsafe extern "C" fn fs_expr_script() -> crate::value::abi_types::ScriptContext {
    // SAFETY: Called on the main thread with a valid current buffer and in-bounds option slot.
    unsafe {
        *(*crate::value::window::host::current_buf())
            .cast::<u8>()
            .add(crate::options::BUFFER_SCRIPT_CONTEXTS)
            .cast::<crate::value::abi_types::ScriptContext>()
            .add(K_BUF_OPT_INCLUDEEXPR)
    }
}

unsafe extern "C" fn fs_insecure() -> bool {
    // SAFETY: Called on the main thread with a valid current window pointer.
    unsafe {
        was_set_insecurely(
            *crate::value::window::host::current_win(),
            K_OPT_INCLUDEEXPR,
            OPT_LOCAL,
        ) != 0
    }
}

unsafe extern "C-unwind" fn fs_set_fname(name: *const u8, len: isize) {
    // SAFETY: Caller passes a valid `name` pointer with `len` bytes on the main thread.
    unsafe { set_vim_var_string(VV_FNAME, name, len) }
}

unsafe extern "C" fn fs_line_message() -> *const u8 {
    c" line ".as_ptr().cast()
}

unsafe extern "C-unwind" fn fs_name_error(name: *const u8) {
    // SAFETY: `name` is null or a valid NUL-terminated string on the main thread.
    unsafe {
        if name.is_null() {
            crate::message::emsg(c"E446: No file name under cursor".as_ptr().cast());
        } else {
            crate::message::semsg_fmt(
                c"E447: Can't find file \"%s\" in path".as_ptr().cast(),
                &[crate::message::FormatArg::Str(name)],
            );
        }
    }
}

unsafe extern "C-unwind" fn fs_apply_cd(event: i32, pattern: *mut u8, directory: *mut u8) {
    // SAFETY: Called on the main thread with valid NUL-terminated `pattern` and `directory`.
    unsafe {
        apply_autocmds(
            event,
            pattern.cast(),
            directory.cast(),
            false,
            *crate::value::window::host::current_buf(),
        );
    }
}

unsafe extern "C" fn fs_local_path() -> *mut u8 {
    // SAFETY: Called on the main thread; `K_OPT_PATH` is a string option.
    unsafe { *crate::options::option_variable(K_OPT_PATH, OPT_LOCAL).cast::<*mut u8>() }
}

unsafe extern "C" fn fs_suffixes() -> *mut u8 {
    // SAFETY: Called on the main thread; `K_OPT_SUFFIXESADD` is a string option.
    unsafe { *crate::options::option_variable(K_OPT_SUFFIXESADD, OPT_LOCAL).cast::<*mut u8>() }
}

unsafe extern "C-unwind" fn fs_find_error(message: *const u8, name: *const u8) {
    // SAFETY: Caller passes valid NUL-terminated format `message` and `name` on the main thread.
    unsafe {
        crate::message::semsg_fmt(message, &[crate::message::FormatArg::Str(name)]);
    }
}

pub(crate) unsafe extern "C-unwind" fn fs_init_error(invalid_depth: bool) {
    // SAFETY: Called on the main thread with static NUL-terminated format strings.
    unsafe {
        if invalid_depth {
            crate::message::semsg_fmt(
                c"E343: Invalid path: '**[number]' must be at the end of the path or be followed by '%s'."
                    .as_ptr()
                    .cast(),
                &[crate::message::FormatArg::Str(PATHSEPSTR.as_ptr())],
            );
        } else {
            crate::message::emsg(c"E854: Path too long for completion".as_ptr().cast());
        }
    }
}

static STATE_HOST: StateCfg = StateCfg {
    mbyte: core::ptr::null(),
    scratch: FF_EXPAND_BUFFER.get(),
    maxpath: MAXPATHL,
    ignore_case: crate::startup::globals_retired::p_fic
        .get()
        .cast_const()
        .cast::<i32>(),
    breaks: utf8proc_grapheme_break_stateful,
    compare: path_fnamecmp,
    compare_n: path_fnamencmp,
    stat: fs_fileid,
    trace_list: None,
};

static CURSOR_HOST: cursor::CursorCfg<crate::value::abi_types::ScriptContext> = cursor::CursorCfg {
    state: &raw const STATE_HOST,
    script: crate::startup::globals_retired::current_sctx
        .get()
        .cast::<crate::value::abi_types::ScriptContext>(),
    visual: crate::startup::globals_retired::VIsual_active
        .get()
        .cast_const()
        .cast::<bool>(),
    file: fs_buffer_name,
    line: get_cursor_line_ptr_c,
    column: fs_column,
    selection: get_visual_text,
    expr: fs_expr,
    expr_script: fs_expr_script,
    insecure: fs_insecure,
    fname: fs_set_fname,
    eval: fs_eval_to_string_safe,
    find: find_file_in_path,
    error: fs_name_error,
    line_msg: fs_line_message,
};

static CD_HOST: cd::CdCfg = cd::CdCfg {
    state: &raw const STATE_HOST,
    namebuf: (crate::startup::globals_retired::NameBuff
        .get()
        .cast::<[u8; MAXPATHL]>())
    .cast(),
    namecap: MAXPATHL,
    alpha: isalpha,
    current_file: fs_buffer_name,
    find: find_directory_in_path,
    cwd: crate::filesystem::operations::reovim_os_dirname,
    cd: crate::filesystem::executable::os_chdir,
    compare: pathcmp,
    #[cfg(windows)]
    normal: psepc.get().cast_const(),
    #[cfg(windows)]
    opposite: psepcN.get().cast_const(),
    #[cfg(not(windows))]
    normal: core::ptr::null(),
    #[cfg(not(windows))]
    opposite: core::ptr::null(),
    pre: EVENT_DIRCHANGEDPRE,
    post: EVENT_DIRCHANGED,
    has: crate::upcalls_l5_input::reovim_upcall_l5i_edit_has_event,
    apply: fs_apply_cd,
};

static FIND_HOST: find::FindCfg = find::FindCfg {
    state: &raw const STATE_HOST,
    options: core::ptr::null(),
    namebuf: (crate::startup::globals_retired::NameBuff
        .get()
        .cast::<[u8; MAXPATHL]>())
    .cast(),
    alpha: isalpha,
    path: crate::startup::globals_retired::p_path
        .get()
        .cast_const()
        .cast::<*mut u8>(),
    cdpath: crate::startup::globals_retired::p_cdpath
        .get()
        .cast_const()
        .cast::<*mut u8>(),
    local: fs_local_path,
    suffixes: fs_suffixes,
    expand: fs_expand_env_esc,
    exists: crate::filesystem::reovim_os_path_exists,
    isdir: crate::filesystem::reovim_os_isdir,
    init: vim_findfile_init,
    next: vim_findfile,
    errors: [
        c"E345: Can't find file \"%s\" in path".as_ptr().cast(),
        c"E344: Can't find directory \"%s\" in cdpath"
            .as_ptr()
            .cast(),
        c"E347: No more file \"%s\" found in path".as_ptr().cast(),
        c"E346: No more directory \"%s\" found in cdpath"
            .as_ptr()
            .cast(),
    ],
    error: fs_find_error,
};

static WALK_HOST: iterate::WalkCfg = iterate::WalkCfg {
    options: core::ptr::null(),
    interrupted: crate::startup::globals_retired::got_int
        .get()
        .cast_const()
        .cast::<bool>(),
    breakcheck: fs_breakcheck,
    expand: expand_wildcards,
    exists: crate::filesystem::reovim_os_path_exists,
    suffixes: fs_suffixes,
    simplify: simplify_filename,
    signed_char: core::ffi::c_char::MIN != 0,
    trace: None,
};

#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn vim_findfile_init(
    path: *mut u8,
    filename: *mut u8,
    filenamelen: usize,
    stopdirs: *mut u8,
    level: i32,
    free_visited: i32,
    find_what: i32,
    search_ctx_arg: *mut Context,
    tagfile: i32,
    rel_fname: *mut u8,
) -> *mut Context {
    // SAFETY: Caller passes valid path/filename/context pointers per the `vim_findfile_init` contract.
    unsafe {
        init::reovim_file_search_init(
            path,
            filename,
            filenamelen,
            stopdirs,
            level,
            free_visited,
            find_what,
            search_ctx_arg,
            tagfile,
            rel_fname,
            PLATFORM_FLAGS,
        )
    }
}

pub unsafe extern "C" fn vim_findfile_cleanup(ctx: *mut Context) {
    // SAFETY: `ctx` is null or a context previously returned by `vim_findfile_init`.
    unsafe { state::reovim_file_search_cleanup(ctx, &STATE_HOST) }
}

pub unsafe extern "C-unwind" fn vim_findfile(search_ctx_arg: *mut Context) -> *mut u8 {
    // SAFETY: `search_ctx_arg` is a live context from `vim_findfile_init` on the main thread.
    unsafe { iterate::reovim_file_search_next(search_ctx_arg, PLATFORM_FLAGS, &WALK_HOST) }
}

pub unsafe extern "C-unwind" fn find_file_in_path(
    ptr: *mut u8,
    len: usize,
    options: i32,
    first: i32,
    rel_fname: *mut u8,
    file_to_find: *mut *mut u8,
    search_ctx: *mut *mut Context,
) -> *mut u8 {
    // SAFETY: Caller passes valid `ptr[..len]` and out-pointers on the main thread.
    unsafe {
        find::reovim_file_search_find_file(
            ptr,
            len,
            options,
            first,
            rel_fname,
            file_to_find,
            search_ctx,
            PLATFORM_FLAGS,
            &FIND_HOST,
        )
    }
}

pub unsafe extern "C-unwind" fn find_directory_in_path(
    ptr: *mut u8,
    len: usize,
    options: i32,
    rel_fname: *mut u8,
    file_to_find: *mut *mut u8,
    search_ctx: *mut *mut Context,
) -> *mut u8 {
    // SAFETY: Caller passes valid `ptr[..len]` and out-pointers on the main thread.
    unsafe {
        find::reovim_file_search_find_dir(
            ptr,
            len,
            options,
            rel_fname,
            file_to_find,
            search_ctx,
            PLATFORM_FLAGS,
            &FIND_HOST,
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn find_file_in_path_option(
    ptr: *mut u8,
    len: usize,
    options: i32,
    first: i32,
    path_option: *mut u8,
    find_what: i32,
    rel_fname: *mut u8,
    suffixes: *mut u8,
    file_to_find: *mut *mut u8,
    search_ctx_arg: *mut *mut Context,
) -> *mut u8 {
    // SAFETY: Caller passes valid path/option strings and out-pointers on the main thread.
    unsafe {
        find::reovim_file_search_option(
            ptr,
            len,
            options,
            first,
            path_option,
            find_what,
            rel_fname,
            suffixes,
            file_to_find,
            search_ctx_arg,
            PLATFORM_FLAGS,
            &FIND_HOST,
        )
    }
}

pub unsafe extern "C-unwind" fn grab_file_name(count: i32, file_lnum: *mut i32) -> *mut u8 {
    // SAFETY: Caller passes null or a writable `file_lnum` pointer on the main thread.
    unsafe { cursor::reovim_file_search_grab(count, file_lnum, PLATFORM_FLAGS, &CURSOR_HOST) }
}

pub unsafe extern "C-unwind" fn file_name_at_cursor(
    options: i32,
    count: i32,
    file_lnum: *mut i32,
) -> *mut u8 {
    // SAFETY: Caller passes null or a writable `file_lnum` pointer on the main thread.
    unsafe {
        cursor::reovim_file_search_at_cursor(
            options,
            count,
            file_lnum,
            PLATFORM_FLAGS,
            &CURSOR_HOST,
        )
    }
}

pub unsafe extern "C-unwind" fn file_name_in_line(
    line: *mut u8,
    col: i32,
    options: i32,
    count: i32,
    rel_fname: *mut u8,
    file_lnum: *mut i32,
) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `line` and optional out-pointers on the main thread.
    unsafe {
        cursor::reovim_file_search_in_line(
            line,
            col,
            options,
            count,
            rel_fname,
            file_lnum,
            PLATFORM_FLAGS,
            &CURSOR_HOST,
        )
    }
}

pub unsafe extern "C-unwind" fn find_file_name_in_path(
    ptr: *mut u8,
    len: usize,
    options: i32,
    count: core::ffi::c_long,
    rel_fname: *mut u8,
) -> *mut u8 {
    // SAFETY: Caller passes valid `ptr[..len]` and optional `rel_fname` on the main thread.
    unsafe {
        cursor::reovim_file_search_name(
            ptr,
            len,
            options,
            count,
            rel_fname,
            PLATFORM_FLAGS,
            &CURSOR_HOST,
        )
    }
}

pub unsafe extern "C-unwind" fn do_autocmd_dirchanged(
    new_dir: *mut u8,
    scope: i32,
    cause: i32,
    pre: bool,
) {
    // SAFETY: Caller passes a valid NUL-terminated `new_dir` path on the main thread.
    unsafe { cd::reovim_file_search_cd_event(new_dir, scope, cause, pre, &CD_HOST) }
}

pub unsafe extern "C-unwind" fn vim_chdirfile(fname: *const u8, cause: i32) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated `fname` path on the main thread.
    unsafe { cd::reovim_file_search_cd_file(fname, cause, PLATFORM_FLAGS, &CD_HOST) }
}

pub unsafe extern "C-unwind" fn vim_chdir(new_dir: *mut u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated `new_dir` path on the main thread.
    unsafe { cd::reovim_file_search_cd(new_dir, &CD_HOST) }
}

pub(crate) fn state_host_ptr() -> *const core::ffi::c_void {
    (&raw const STATE_HOST).cast()
}
