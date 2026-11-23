//! File search contexts and the stacks and visited sets shared with Neovim.
use super::identity::FileId;
use crate::allocation::AllocationHost;
use crate::decoration::ApiString;
use crate::grapheme::Break;
use crate::value::mbyte::MbyteHost;

mod cd;
mod cursor;
mod find;
mod init;
mod iterate;
mod state;

#[repr(C)]
struct Stack {
    prev: *mut Stack,
    fixed: ApiString,
    wild: ApiString,
    names: *mut *mut u8,
    count: i32,
    index: i32,
    stage: i32,
    level: i32,
    empty_star: i32,
}
#[repr(C)]
struct Visited {
    next: *mut Visited,
    wild: *mut u8,
    valid: bool,
    id: FileId,
    name: [u8; 0],
}
#[repr(C)]
struct List {
    next: *mut List,
    name: *mut u8,
    visited: *mut Visited,
}
#[repr(C)]
pub struct Context {
    stack: *mut Stack,
    files: *mut List,
    dirs: *mut List,
    file_lists: *mut List,
    dir_lists: *mut List,
    file: ApiString,
    start: ApiString,
    fixed: ApiString,
    wild: ApiString,
    level: i32,
    stops: *mut ApiString,
    what: i32,
    tag: i32,
}
#[repr(C)]
struct StateHost {
    alloc: *const AllocationHost,
    mbyte: *const MbyteHost,
    scratch: *mut ApiString,
    maxpath: usize,
    ignore_case: *const i32,
    breaks: Break,
    compare: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    compare_n: unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
    stat: unsafe extern "C" fn(*const u8, *mut FileId) -> bool,
    trace_list: Option<unsafe extern "C" fn(bool, *const u8)>,
}

unsafe impl Sync for StateHost {}
unsafe impl Sync for cd::CdCfg {}
unsafe impl Sync for cursor::CursorCfg {}
unsafe impl Sync for find::FindCfg {}
unsafe impl Sync for init::InitHost {}
unsafe impl Sync for iterate::WalkCfg {}

const MAXPATHL: usize = 4096;
const VV_FNAME: i32 = 12;
const EVENT_DIRCHANGED: i32 = 44;
const EVENT_DIRCHANGEDPRE: i32 = 45;
const OPT_LOCAL: i32 = 0x02;
const K_OPT_INCLUDEEXPR: i32 = 146;
const K_BUF_OPT_INCLUDEEXPR: usize = 46;
const K_OPT_PATH: i32 = 217;
const K_OPT_SUFFIXESADD: i32 = 296;

#[cfg(unix)]
const PLATFORM_FLAGS: u32 = 1;
#[cfg(windows)]
const PLATFORM_FLAGS: u32 = 2 | 4;

#[cfg(windows)]
const PATHSEPSTR: &[u8] = b"\\\0";
#[cfg(not(windows))]
const PATHSEPSTR: &[u8] = b"/\0";

static mut FF_EXPAND_BUFFER: ApiString = ApiString {
    data: core::ptr::null_mut(),
    size: 0,
};

unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    static reovim_mbyte_host: MbyteHost;
    static reovim_option_host: crate::options::OptionHost;
    static reovim_evaluator_host: crate::value::expression::evaluator::EvaluatorHost;
    static reovim_value_host: crate::value::ValueHost;
    static reovim_text_host: crate::value::expression::text::TextHost;
    static mut NameBuff: [u8; MAXPATHL];
    static p_fic: i32;
    static mut current_sctx: crate::value::expression::evaluator::parser::ScriptContext;
    static VIsual_active: bool;
    static p_path: *mut u8;
    static p_cdpath: *mut u8;
    static p_cpo: *mut u8;
    static got_int: bool;
    #[cfg(windows)]
    static psepc: core::ffi::c_char;
    #[cfg(windows)]
    static psepcN: core::ffi::c_char;
    fn utf8proc_grapheme_break_stateful(c1: i32, c2: i32, state: *mut i32) -> bool;
    fn path_fnamecmp(a: *const u8, b: *const u8) -> i32;
    fn path_fnamencmp(a: *const u8, b: *const u8, n: usize) -> i32;
    fn get_cursor_line_ptr() -> *mut u8;
    fn was_set_insecurely(win: *mut core::ffi::c_void, opt_idx: i32, opt_flags: i32) -> i32;
    fn set_vim_var_string(nr: i32, val: *const u8, len: isize);
    fn has_event(event: i32) -> bool;
    fn isalpha(c: i32) -> i32;
    fn pathcmp(p: *const u8, q: *const u8, maxlen: i32) -> i32;
    fn FullName_save(fname: *const u8, force: bool) -> *mut u8;
    fn vim_FullName(
        fname: *const core::ffi::c_char,
        buf: *mut core::ffi::c_char,
        len: usize,
        force: bool,
    ) -> i32;
    fn strtol(s: *const u8, end: *mut *mut u8, base: i32) -> core::ffi::c_long;
    fn os_breakcheck();
    fn simplify_filename(filename: *mut u8) -> usize;
}

unsafe extern "C-unwind" {
    fn apply_autocmds(
        event: i32,
        fname: *const core::ffi::c_char,
        fname_io: *const core::ffi::c_char,
        force: bool,
        buf: *mut core::ffi::c_void,
    ) -> bool;
    fn get_visual_text(cap: *mut core::ffi::c_void, pp: *mut *mut u8, lenp: *mut usize) -> bool;
    fn eval_to_string_safe(arg: *mut u8, use_sandbox: bool, keep_script_version: bool) -> *mut u8;
    fn expand_wildcards(
        num_pat: i32,
        pat: *mut *mut u8,
        num_file: *mut i32,
        file: *mut *mut *mut u8,
        flags: i32,
    ) -> i32;
}

unsafe extern "C" fn fs_full_name(fname: *const u8, buf: *mut u8, len: usize, force: bool) -> i32 {
    unsafe { vim_FullName(fname.cast(), buf.cast(), len, force) }
}

unsafe extern "C-unwind" fn fs_breakcheck() {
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
    unsafe {
        crate::environment::expand::reovim_expand_env_esc(src, dst, dstlen, esc, one, startstr)
    }
}

unsafe extern "C" fn fs_fileid(path: *const u8, id: *mut FileId) -> bool {
    unsafe { crate::filesystem::reovim_os_fileid(path, id.cast()) }
}

unsafe extern "C" fn fs_buffer_name() -> *mut u8 {
    unsafe {
        let win = &crate::value::window::reovim_window_host;
        *(*win.current_buf)
            .cast::<u8>()
            .add(win.buffer_full_name)
            .cast::<*mut u8>()
    }
}

unsafe extern "C" fn fs_column() -> i32 {
    unsafe {
        let win = &crate::value::window::reovim_window_host;
        (*(*win.current_win)
            .cast::<u8>()
            .add(win.win_cursor)
            .cast::<crate::value::mbyte::Position>())
        .col
    }
}

unsafe extern "C" fn fs_expr() -> *mut u8 {
    unsafe {
        *crate::options::option_variable(&reovim_option_host, K_OPT_INCLUDEEXPR, OPT_LOCAL)
            .cast::<*mut u8>()
    }
}

unsafe extern "C" fn fs_expr_script() -> crate::value::expression::evaluator::parser::ScriptContext
{
    unsafe {
        let win = &crate::value::window::reovim_window_host;
        *(*win.current_buf)
            .cast::<u8>()
            .add(reovim_option_host.buffer_script_contexts)
            .cast::<crate::value::expression::evaluator::parser::ScriptContext>()
            .add(K_BUF_OPT_INCLUDEEXPR)
    }
}

unsafe extern "C" fn fs_insecure() -> bool {
    unsafe {
        let win = &crate::value::window::reovim_window_host;
        was_set_insecurely(*win.current_win, K_OPT_INCLUDEEXPR, OPT_LOCAL) != 0
    }
}

unsafe extern "C-unwind" fn fs_set_fname(name: *const u8, len: isize) {
    unsafe { set_vim_var_string(VV_FNAME, name, len) }
}

unsafe extern "C" fn fs_line_message() -> *const u8 {
    c" line ".as_ptr().cast()
}

unsafe extern "C-unwind" fn fs_name_error(name: *const u8) {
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
    unsafe {
        let win = &crate::value::window::reovim_window_host;
        apply_autocmds(
            event,
            pattern.cast(),
            directory.cast(),
            false,
            *win.current_buf,
        );
    }
}

unsafe extern "C" fn fs_local_path() -> *mut u8 {
    unsafe {
        *crate::options::option_variable(&reovim_option_host, K_OPT_PATH, OPT_LOCAL)
            .cast::<*mut u8>()
    }
}

unsafe extern "C" fn fs_suffixes() -> *mut u8 {
    unsafe {
        *crate::options::option_variable(&reovim_option_host, K_OPT_SUFFIXESADD, OPT_LOCAL)
            .cast::<*mut u8>()
    }
}

unsafe extern "C-unwind" fn fs_find_error(message: *const u8, name: *const u8) {
    unsafe {
        crate::message::semsg_fmt(message, &[crate::message::FormatArg::Str(name)]);
    }
}

unsafe extern "C-unwind" fn fs_init_error(invalid_depth: bool) {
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

static STATE_HOST: StateHost = StateHost {
    alloc: &raw const reovim_allocation_host,
    mbyte: &raw const reovim_mbyte_host,
    scratch: &raw mut FF_EXPAND_BUFFER,
    maxpath: MAXPATHL,
    ignore_case: &raw const p_fic,
    breaks: utf8proc_grapheme_break_stateful,
    compare: path_fnamecmp,
    compare_n: path_fnamencmp,
    stat: fs_fileid,
    trace_list: None,
};

static CURSOR_HOST: cursor::CursorCfg = cursor::CursorCfg {
    state: &raw const STATE_HOST,
    text: &raw const reovim_text_host,
    script: &raw mut current_sctx,
    visual: &raw const VIsual_active,
    file: fs_buffer_name,
    line: get_cursor_line_ptr,
    column: fs_column,
    selection: get_visual_text,
    expr: fs_expr,
    expr_script: fs_expr_script,
    insecure: fs_insecure,
    fname: fs_set_fname,
    eval: eval_to_string_safe,
    find: find_file_in_path,
    error: fs_name_error,
    line_msg: fs_line_message,
};

static CD_HOST: cd::CdCfg = cd::CdCfg {
    state: &raw const STATE_HOST,
    values: &raw const reovim_value_host,
    evaluator: &raw const reovim_evaluator_host,
    namebuf: (&raw mut NameBuff).cast(),
    namecap: MAXPATHL,
    alpha: isalpha,
    current_file: fs_buffer_name,
    find: find_directory_in_path,
    cwd: crate::filesystem::operations::reovim_os_dirname,
    cd: crate::filesystem::executable::os_chdir,
    compare: pathcmp,
    #[cfg(windows)]
    normal: &raw const psepc,
    #[cfg(windows)]
    opposite: &raw const psepcN,
    #[cfg(not(windows))]
    normal: core::ptr::null(),
    #[cfg(not(windows))]
    opposite: core::ptr::null(),
    pre: EVENT_DIRCHANGEDPRE,
    post: EVENT_DIRCHANGED,
    has: has_event,
    apply: fs_apply_cd,
};

static FIND_HOST: find::FindCfg = find::FindCfg {
    state: &raw const STATE_HOST,
    options: &raw const reovim_option_host,
    namebuf: (&raw mut NameBuff).cast(),
    alpha: isalpha,
    path: &raw const p_path,
    cdpath: &raw const p_cdpath,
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

static INIT_HOST: init::InitHost = init::InitHost {
    state: &raw const STATE_HOST,
    sep: PATHSEPSTR.as_ptr(),
    cpo: &raw const p_cpo,
    alpha: isalpha,
    cwd: crate::filesystem::operations::reovim_os_dirname,
    save_name: FullName_save,
    full_name: fs_full_name,
    isdir: crate::filesystem::reovim_os_isdir,
    error: fs_init_error,
    parse: strtol,
};

static WALK_HOST: iterate::WalkCfg = iterate::WalkCfg {
    init: &raw const INIT_HOST,
    options: &raw const reovim_option_host,
    interrupted: &raw const got_int,
    breakcheck: fs_breakcheck,
    expand: expand_wildcards,
    exists: crate::filesystem::reovim_os_path_exists,
    suffixes: fs_suffixes,
    simplify: simplify_filename,
    signed_char: core::ffi::c_char::MIN < 0,
    trace: None,
};

#[unsafe(export_name = "vim_findfile_init")]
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
            &INIT_HOST,
        )
    }
}

#[unsafe(export_name = "vim_findfile_stopdir")]
pub unsafe extern "C" fn vim_findfile_stopdir(buf: *mut u8) -> *mut u8 {
    unsafe { state::reovim_file_search_split_stopdir(buf) }
}

#[unsafe(export_name = "vim_findfile_cleanup")]
pub unsafe extern "C" fn vim_findfile_cleanup(ctx: *mut Context) {
    unsafe { state::reovim_file_search_cleanup(ctx, &STATE_HOST) }
}

#[unsafe(export_name = "vim_findfile")]
pub unsafe extern "C-unwind" fn vim_findfile(search_ctx_arg: *mut Context) -> *mut u8 {
    unsafe { iterate::reovim_file_search_next(search_ctx_arg, PLATFORM_FLAGS, &WALK_HOST) }
}

#[unsafe(export_name = "find_file_in_path")]
pub unsafe extern "C-unwind" fn find_file_in_path(
    ptr: *mut u8,
    len: usize,
    options: i32,
    first: i32,
    rel_fname: *mut u8,
    file_to_find: *mut *mut u8,
    search_ctx: *mut *mut Context,
) -> *mut u8 {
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

#[unsafe(export_name = "find_directory_in_path")]
pub unsafe extern "C-unwind" fn find_directory_in_path(
    ptr: *mut u8,
    len: usize,
    options: i32,
    rel_fname: *mut u8,
    file_to_find: *mut *mut u8,
    search_ctx: *mut *mut Context,
) -> *mut u8 {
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

#[unsafe(export_name = "find_file_in_path_option")]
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

#[unsafe(export_name = "grab_file_name")]
pub unsafe extern "C-unwind" fn grab_file_name(count: i32, file_lnum: *mut i32) -> *mut u8 {
    unsafe { cursor::reovim_file_search_grab(count, file_lnum, PLATFORM_FLAGS, &CURSOR_HOST) }
}

#[unsafe(export_name = "file_name_at_cursor")]
pub unsafe extern "C-unwind" fn file_name_at_cursor(
    options: i32,
    count: i32,
    file_lnum: *mut i32,
) -> *mut u8 {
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

#[unsafe(export_name = "file_name_in_line")]
pub unsafe extern "C-unwind" fn file_name_in_line(
    line: *mut u8,
    col: i32,
    options: i32,
    count: i32,
    rel_fname: *mut u8,
    file_lnum: *mut i32,
) -> *mut u8 {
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

#[unsafe(export_name = "find_file_name_in_path")]
pub unsafe extern "C-unwind" fn find_file_name_in_path(
    ptr: *mut u8,
    len: usize,
    options: i32,
    count: core::ffi::c_long,
    rel_fname: *mut u8,
) -> *mut u8 {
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

#[unsafe(export_name = "do_autocmd_dirchanged")]
pub unsafe extern "C-unwind" fn do_autocmd_dirchanged(
    new_dir: *mut u8,
    scope: i32,
    cause: i32,
    pre: bool,
) {
    unsafe { cd::reovim_file_search_cd_event(new_dir, scope, cause, pre, &CD_HOST) }
}

#[unsafe(export_name = "vim_chdirfile")]
pub unsafe extern "C-unwind" fn vim_chdirfile(fname: *const u8, cause: i32) -> i32 {
    unsafe { cd::reovim_file_search_cd_file(fname, cause, PLATFORM_FLAGS, &CD_HOST) }
}

#[unsafe(export_name = "vim_chdir")]
pub unsafe extern "C-unwind" fn vim_chdir(new_dir: *mut u8) -> i32 {
    unsafe { cd::reovim_file_search_cd(new_dir, &CD_HOST) }
}
