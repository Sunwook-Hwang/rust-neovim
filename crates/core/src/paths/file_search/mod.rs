//! File search contexts and the stacks and visited sets shared with Neovim.
use super::identity::FileId;

mod cd;
pub use reovim_storage::paths::file_search::{
    Context, StateCfg, cursor, find, init, iterate, state,
};

const MAXPATHL: usize = 4096;
const VV_FNAME: i32 = 12;
const EVENT_DIRCHANGED: i32 = 44;
const EVENT_DIRCHANGEDPRE: i32 = 45;
const OPT_LOCAL: i32 = 0x02;
use crate::options::ids::K_OPT_INCLUDEEXPR;
const K_BUF_OPT_INCLUDEEXPR: usize = 46;

#[cfg(unix)]
const PLATFORM_FLAGS: u32 = 1;
#[cfg(windows)]
const PLATFORM_FLAGS: u32 = 2 | 4;

use crate::autocmd::apply_autocmds;
use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::paths::retired::{
    entry_expand_wildcards as expand_wildcards, entry_path_fnamecmp as path_fnamecmp,
    entry_path_fnamencmp as path_fnamencmp, entry_pathcmp as pathcmp,
    entry_simplify_filename as simplify_filename, isalpha,
};
use crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck as os_breakcheck;
extern "C" fn get_cursor_line_ptr_c() -> *mut u8 {
    crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_line_ptr()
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

extern "C-unwind" fn fs_breakcheck() {
    os_breakcheck()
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

fn fs_fileid(path: &core::ffi::CStr) -> Option<FileId> {
    crate::filesystem::fileinfo(path).map(|stat| stat.id())
}

extern "C" fn fs_buffer_name() -> *mut u8 {
    crate::value::window::host::curbuf_live().map_or(core::ptr::null_mut(), |b| {
        b.read(reovim_base::typed_refs::buf::FULL_NAME)
    })
}

extern "C" fn fs_column() -> i32 {
    crate::value::window::host::curwin_live()
        .map_or(0, |w| w.read(reovim_base::typed_refs::win::CURSOR).col)
}

extern "C" fn fs_expr() -> *mut u8 {
    crate::value::window::host::curbuf_live()
        .expect("live curbuf")
        .read(reovim_base::typed_refs::buf::INCLUDEEXPR)
}

extern "C" fn fs_expr_script() -> crate::value::abi_types::ScriptContext {
    let buf = crate::value::window::host::curbuf_live().expect("live curbuf");
    // SAFETY: Main thread with a live current buffer and in-bounds `K_BUF_OPT_INCLUDEEXPR` slot.
    unsafe {
        *buf.as_ptr()
            .cast::<u8>()
            .add(crate::options::BUFFER_SCRIPT_CONTEXTS)
            .cast::<crate::value::abi_types::ScriptContext>()
            .add(K_BUF_OPT_INCLUDEEXPR)
    }
}

extern "C" fn fs_insecure() -> bool {
    let win = crate::value::window::host::curwin_live().expect("live curwin");
    // SAFETY: Main thread with a live current window pointer.
    unsafe { was_set_insecurely(win.as_ptr(), K_OPT_INCLUDEEXPR, OPT_LOCAL) != 0 }
}

unsafe extern "C-unwind" fn fs_set_fname(name: *const u8, len: isize) {
    // SAFETY: Caller passes a valid `name` pointer with `len` bytes on the main thread.
    unsafe { set_vim_var_string(VV_FNAME, name, len) }
}

extern "C" fn fs_line_message() -> *const u8 {
    c" line ".as_ptr().cast()
}

unsafe extern "C-unwind" fn fs_name_error(name: *const u8) {
    // SAFETY: `name` is null or a valid NUL-terminated string on the main thread.
    unsafe {
        if name.is_null() {
            crate::message::emsg_cstr(c"E446: No file name under cursor");
        } else {
            crate::message::semsg_fmt(
                c"E447: Can't find file \"%s\" in path",
                &[crate::message::FormatArg::from_ptr(name)],
            );
        }
    }
}

pub(super) fn fs_apply_cd(event: i32, pattern: &core::ffi::CStr, directory: &core::ffi::CStr) {
    let cur_buf =
        crate::value::window::host::curbuf_live().map_or(core::ptr::null_mut(), |b| b.as_ptr());
    // SAFETY: Called on the main thread with valid NUL-terminated `pattern` and `directory`.
    unsafe {
        apply_autocmds(
            event,
            pattern.as_ptr().cast(),
            directory.as_ptr().cast(),
            false,
            cur_buf,
        );
    }
}

extern "C" fn fs_local_path() -> *mut u8 {
    crate::value::window::host::curbuf_live()
        .expect("live curbuf")
        .read(reovim_base::typed_refs::buf::PATH)
}

extern "C" fn fs_suffixes() -> *mut u8 {
    crate::value::window::host::curbuf_live()
        .expect("live curbuf")
        .read(reovim_base::typed_refs::buf::SUFFIXESADD)
}

unsafe extern "C-unwind" fn fs_find_error(message: *const u8, name: *const u8) {
    // SAFETY: Caller passes valid NUL-terminated format `message` and `name` on the main thread.
    unsafe {
        crate::message::semsg_fmt(
            core::ffi::CStr::from_ptr(message.cast()),
            &[crate::message::FormatArg::from_ptr(name)],
        );
    }
}

static STATE_HOST: StateCfg = StateCfg {
    maxpath: MAXPATHL,
    ignore_case: &reovim_base::option_values::FILEIGNORECASE,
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

static FIND_HOST: find::FindCfg = find::FindCfg {
    state: &raw const STATE_HOST,
    options: core::ptr::null(),
    namebuf: (crate::startup::globals_retired::NameBuff
        .get()
        .cast::<[u8; MAXPATHL]>())
    .cast(),
    alpha: isalpha,
    path: &reovim_base::option_values::PATH,
    cdpath: &reovim_base::option_values::CDPATH,
    local: fs_local_path,
    suffixes: fs_suffixes,
    expand: fs_expand_env_esc,
    init: vim_findfile_init,
    next: vim_findfile,
    errors: [
        E_CANT_FIND_FILE.as_ptr().cast(),
        c"E344: Can't find directory \"%s\" in cdpath"
            .as_ptr()
            .cast(),
        E_NO_MORE_FILE.as_ptr().cast(),
        c"E346: No more directory \"%s\" found in cdpath"
            .as_ptr()
            .cast(),
    ],
    error: fs_find_error,
};

static WALK_HOST: iterate::WalkCfg = iterate::WalkCfg {
    options: core::ptr::null(),
    breakcheck: fs_breakcheck,
    expand: expand_wildcards,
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

pub(super) fn find_directory_in_path(
    name: &core::ffi::CStr,
    options: i32,
) -> Option<std::ffi::CString> {
    // The search temporarily writes a NUL behind the name slice.
    let mut buf = name.to_bytes_with_nul().to_vec();
    let (mut searched, mut ctx) = (core::ptr::null_mut(), core::ptr::null_mut());
    // SAFETY: `buf` owns a writable NUL-terminated path; `searched`/`ctx` are freed before return.
    unsafe {
        let dir = find::reovim_file_search_find_dir(
            buf.as_mut_ptr(),
            buf.len() - 1,
            options,
            fs_buffer_name(),
            &mut searched,
            &mut ctx,
            PLATFORM_FLAGS,
            &FIND_HOST,
        );
        crate::allocation::reovim_xfree(searched.cast());
        state::reovim_file_search_cleanup(ctx, &STATE_HOST);
        if dir.is_null() {
            return None;
        }
        let owned = core::ffi::CStr::from_ptr(dir.cast()).to_owned();
        crate::allocation::reovim_xfree(dir.cast());
        Some(owned)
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

pub(crate) fn file_name_in_line(
    line: &core::ffi::CStr,
    col: i32,
    options: i32,
    count: i32,
    rel_fname: Option<&core::ffi::CStr>,
    file_lnum: Option<&mut i32>,
) -> *mut u8 {
    // The search may temporarily write a NUL into the line buffer when formatting errors.
    let mut buf = line.to_bytes_with_nul().to_vec();
    let rel_ptr = rel_fname.map_or(core::ptr::null_mut(), |p| p.as_ptr().cast_mut().cast());
    let lnum_ptr = file_lnum.map_or(core::ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `buf` owns a writable NUL-terminated line; `rel_ptr` is read-only and valid for the call.
    unsafe {
        cursor::reovim_file_search_in_line(
            buf.as_mut_ptr(),
            col,
            options,
            count,
            rel_ptr,
            lnum_ptr,
            PLATFORM_FLAGS,
            &CURSOR_HOST,
        )
    }
}

pub(crate) fn find_file_name_in_path(
    text: &[u8],
    options: i32,
    count: core::ffi::c_long,
    rel_fname: Option<&core::ffi::CStr>,
) -> *mut u8 {
    // The search may temporarily write a NUL at `buf[text.len()]` when formatting errors.
    let mut buf = Vec::with_capacity(text.len() + 1);
    buf.extend_from_slice(text);
    buf.push(0);
    let rel_ptr = rel_fname.map_or(core::ptr::null_mut(), |p| p.as_ptr().cast_mut().cast());
    // SAFETY: `buf` owns `text.len() + 1` writable bytes; `rel_ptr` is read-only and valid for the call.
    unsafe {
        cursor::reovim_file_search_name(
            buf.as_mut_ptr(),
            text.len(),
            options,
            count,
            rel_ptr,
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
    let dir = unsafe { core::ffi::CStr::from_ptr(new_dir.cast()) };
    cd::reovim_file_search_cd_event(dir, scope, cause, pre);
}

pub unsafe extern "C-unwind" fn vim_chdirfile(fname: *const u8, cause: i32) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated `fname` path on the main thread.
    let file = unsafe { core::ffi::CStr::from_ptr(fname.cast()) };
    cd::reovim_file_search_cd_file(file, cause, PLATFORM_FLAGS)
}

pub unsafe extern "C-unwind" fn vim_chdir(new_dir: *mut u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated `new_dir` path on the main thread.
    let dir = unsafe { core::ffi::CStr::from_ptr(new_dir.cast()) };
    cd::reovim_file_search_cd(dir)
}

pub(crate) fn state_host_ptr() -> *const core::ffi::c_void {
    (&raw const STATE_HOST).cast()
}

/// `e_cant_find_file_str_in_path`: `%s` is the file name.
pub const E_CANT_FIND_FILE: &core::ffi::CStr = c"E345: Can't find file \"%s\" in path";
/// `e_no_more_file_str_found_in_path`: `%s` is the file name.
pub const E_NO_MORE_FILE: &core::ffi::CStr = c"E347: No more file \"%s\" found in path";
