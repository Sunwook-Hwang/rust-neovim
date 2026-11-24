//! Retired `ex_session.c` (REOVIM_RUST_CORE): its 4 C entry points, 6 host tables,
//! `did_lcd` state, offset/command/default arrays, and static C callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    SessionHost,
    globals::GlobalsHost,
    opens::OpensHost,
    path::{PathHost, reovim_ex_loadview},
    reovim_put_eol, reovim_put_line,
    view::ViewHost,
    write::{WriteHost, reovim_ex_mkrc},
};
use crate::{
    allocation::AllocationHost,
    options::OptionHost,
    value::{Dict, ValueHost},
};
use core::{ffi::c_void, ptr};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    static reovim_option_host: OptionHost;
    static reovim_value_host: ValueHost;

    static ssop_flags: u32;
    static vop_flags: u32;
    static topframe: *const c_void;
    static Rows: i32;
    static Columns: i32;
    static p_acd: i32;
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static p_vdir: *const u8;
    static hash_removed: u8;
    static global_alist: u8;
    static firstbuf: *const c_void;
    static first_tabpage: *const c_void;
    static curtab: *const c_void;
    static firstwin: *mut c_void;
    static globaldir: *const u8;
    static p_stal: i64;
    static p_wh: i64;
    static p_wiw: i64;
    static p_shm: *const u8;
    static p_hls: i32;
    static no_hlsearch: bool;

    fn home_replace_save(buf: *mut c_void, src: *const u8) -> *mut u8;
    fn utfc_ptr2len(p: *const u8) -> i32;
    fn alist_name(aep: *mut c_void) -> *mut u8;
    fn vim_FullName(fname: *const u8, buf: *mut u8, len: usize, force: bool) -> i32;
    fn add_pathsep(p: *mut u8) -> bool;
    fn do_source(fname: *mut u8, check_other: bool, is_vimrc: i32, ret_sid: *mut i32) -> i32;
    fn emsg(s: *const u8) -> bool;
    fn get_globvar_dict() -> *const Dict;
    fn buflist_findnr(nr: i32) -> *const c_void;
    fn makemap(fd: *mut c_void, buf: *mut c_void) -> i32;
    fn makeset(fd: *mut c_void, opt_flags: i32, local_only: bool) -> i32;
    fn makefoldset(fd: *mut c_void) -> i32;
    fn put_folds(fd: *mut c_void, wp: *mut c_void) -> i32;
    fn tabpage_index(ftp: *mut c_void) -> i32;
    fn os_isdir(name: *const u8) -> bool;
    fn vim_mkdir_emsg(name: *const u8, prot: i32) -> i32;
    fn open_exfile(fname: *mut u8, forceit: i32, mode: *const u8) -> *mut c_void;
    fn os_dirname(buf: *mut u8, len: usize) -> i32;
    fn vim_chdirfile(fname: *mut u8, trigger_autocmd: i32) -> i32;
    fn shorten_fnames(force: bool);
    fn fclose(stream: *mut c_void) -> i32;
    fn set_vim_var_string(idx: i32, val: *const u8, len: isize);
    fn apply_autocmds(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool;
}

/// `sizeof(aentry_T)`
const AENTRY_SIZE: usize = 16;
/// `MAXPATHL`
const MAXPATHL: usize = 4096;
/// `DOSO_NONE`
const DOSO_NONE: i32 = 0;
/// `sizeof(taggy_T)`
const TAGGY_SIZE: usize = 64;
/// `kCdCauseOther`
const CD_CAUSE_OTHER: i32 = -1;
/// `VV_THIS_SESSION`
const VV_THIS_SESSION: i32 = 7;
/// `EVENT_SESSIONWRITEPOST`
const EVENT_SESSIONWRITEPOST: i32 = 99;
/// `offsetof(exarg_T, arg)`
const EXARG_ARG_OFFSET: usize = 0;

#[cfg(unix)]
const PATH_FLAGS: u32 = 1;
#[cfg(windows)]
const PATH_FLAGS: u32 = 2 | 4;
#[cfg(not(any(unix, windows)))]
const PATH_FLAGS: u32 = 0;

/// Whether `:lcd` or `:tcd` was produced for a session (`static int did_lcd`).
static mut did_lcd: i32 = 0;

#[repr(transparent)]
struct ConstPtr(*const u8);
// SAFETY: pointers refer to immutable process-lifetime C string literals.
unsafe impl Sync for ConstPtr {}

static reovim_session_offsets: [usize; 18] = [
    148, 596, 112, 420, 448, 432, 444, 10417, 8, 0, 48, 32, 56, 12, 176, 12480, 11170, 10152,
];

static reovim_session_path_offsets: [usize; 2] = [168, 160];

static reovim_view_offsets: [usize; 19] = [
    776, 0, 224, 792, 784, 788, 10296, 10300, 9016, 0, 160, 768, 10172, 500, 136, 364, 140, 1108,
    384,
];

static reovim_opens_offsets: [usize; 8] = [120, 136, 288, 304, 8, 8, 40, 16];

static reovim_write_offsets: [usize; 3] = [64, 0, 76];

/// `CMD_mkview`, `CMD_mksession`, `CMD_mkvimrc`.
static reovim_write_commands: [i32; 3] = [286, 283, 285];

/// `VIMRC_FILE`, `SESSION_FILE`, `EXRC_FILE`.
static reovim_write_defaults: [ConstPtr; 3] = [
    ConstPtr(c".nvimrc".as_ptr().cast()),
    ConstPtr(c"Session.vim".as_ptr().cast()),
    ConstPtr(c".exrc".as_ptr().cast()),
];

// Static callbacks ported 1:1 from `ex_session.c`.

unsafe extern "C-unwind" fn reovim_session_home(name: *const u8) -> *mut u8 {
    unsafe { home_replace_save(ptr::null_mut(), name) }
}

unsafe extern "C" fn reovim_session_entry(entry: *mut c_void) -> *mut u8 {
    unsafe { alist_name(entry) }
}

unsafe extern "C-unwind" fn reovim_session_full_name(
    fname: *const u8,
    buf: *mut u8,
    len: usize,
    force: bool,
) -> i32 {
    unsafe { vim_FullName(fname, buf, len, force) }
}

unsafe extern "C-unwind" fn reovim_session_source(name: *const u8) -> i32 {
    unsafe { do_source(name.cast_mut(), false, DOSO_NONE, ptr::null_mut()) }
}

unsafe extern "C-unwind" fn reovim_session_path_error(kind: i32, name: *const u8) {
    unsafe {
        if kind == 0 {
            let _ = emsg(c"E32: No file name".as_ptr().cast());
        } else {
            let _ = crate::message::semsg_fmt(
                c"E484: Can't open file %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str(name)],
            );
        }
    }
}

unsafe extern "C" fn reovim_view_find_buffer(number: i32) -> *const c_void {
    unsafe { buflist_findnr(number) }
}

unsafe extern "C-unwind" fn reovim_view_mappings(file: *mut c_void, buffer: *const c_void) -> i32 {
    unsafe { makemap(file, buffer.cast_mut()) }
}

unsafe extern "C-unwind" fn reovim_view_options(file: *mut c_void, flags: i32, local: bool) -> i32 {
    unsafe { makeset(file, flags, local) }
}

unsafe extern "C-unwind" fn reovim_view_fold_options(file: *mut c_void) -> i32 {
    unsafe { makefoldset(file) }
}

unsafe extern "C-unwind" fn reovim_view_folds(file: *mut c_void, window: *const c_void) -> i32 {
    unsafe { put_folds(file, window.cast_mut()) }
}

unsafe extern "C" fn reovim_session_tab_index(tab: *const c_void) -> i32 {
    unsafe { tabpage_index(tab.cast_mut()) }
}

unsafe extern "C-unwind" fn reovim_write_mkdir(name: *const u8, prot: i32) -> i32 {
    unsafe { vim_mkdir_emsg(name, prot) }
}

unsafe extern "C-unwind" fn reovim_write_open(name: *const u8, force: i32) -> *mut c_void {
    unsafe { open_exfile(name.cast_mut(), force, c"wb".as_ptr().cast()) }
}

unsafe extern "C-unwind" fn reovim_write_chdir(name: *const u8) -> i32 {
    unsafe { crate::filesystem::executable::os_chdir(name) }
}

unsafe extern "C-unwind" fn reovim_write_file_directory(name: *const u8) -> i32 {
    unsafe { vim_chdirfile(name.cast_mut(), CD_CAUSE_OTHER) }
}

unsafe extern "C-unwind" fn reovim_write_shorten() {
    unsafe { shorten_fnames(true) }
}

unsafe extern "C-unwind" fn reovim_write_error(kind: i32) {
    unsafe {
        let msg = if kind == 0 {
            c"E459: Cannot go back to previous directory"
        } else {
            c"E80: Error while writing"
        };
        let _ = emsg(msg.as_ptr().cast());
    }
}

unsafe extern "C-unwind" fn reovim_write_set_session(name: *const u8) {
    unsafe { set_vim_var_string(VV_THIS_SESSION, name, -1) }
}

unsafe extern "C-unwind" fn reovim_write_post(buffer: *mut c_void) {
    unsafe {
        let _ = apply_autocmds(
            EVENT_SESSIONWRITEPOST,
            ptr::null_mut(),
            ptr::null_mut(),
            false,
            buffer,
        );
    }
}

// SAFETY: host tables are immutable and their pointers name process-lifetime objects.
unsafe impl Sync for SessionHost {}
unsafe impl Sync for PathHost {}
unsafe impl Sync for GlobalsHost {}
unsafe impl Sync for ViewHost {}
unsafe impl Sync for OpensHost {}
unsafe impl Sync for WriteHost {}

#[unsafe(no_mangle)]
pub static reovim_session_host: SessionHost = SessionHost {
    flags: &raw const ssop_flags,
    topframe: (&raw const topframe).cast(),
    rows: &raw const Rows,
    columns: &raw const Columns,
    offsets: (&raw const reovim_session_offsets).cast(),
};

#[unsafe(no_mangle)]
pub static reovim_session_path_host: PathHost = PathHost {
    allocation: &raw const reovim_allocation_host,
    options: &raw const reovim_option_host,
    flags: &raw const ssop_flags,
    autochdir: &raw const p_acd,
    did_lcd: &raw const did_lcd,
    current_buffer: (&raw const curbuf).cast(),
    view_directory: (&raw const p_vdir).cast(),
    offsets: (&raw const reovim_session_path_offsets).cast(),
    entry_size: AENTRY_SIZE,
    path_capacity: MAXPATHL,
    path_flags: PATH_FLAGS,
    home: reovim_session_home,
    cluster: utfc_ptr2len,
    entry_name: reovim_session_entry,
    full_name: reovim_session_full_name,
    add_separator: add_pathsep,
    source: reovim_session_source,
    error: reovim_session_path_error,
};

#[unsafe(no_mangle)]
pub static reovim_session_globals_host: GlobalsHost = GlobalsHost {
    values: &raw const reovim_value_host,
    options: &raw const reovim_option_host,
    removed: &raw const hash_removed,
    variables: get_globvar_dict,
};

#[unsafe(no_mangle)]
pub static reovim_session_view_host: ViewHost = ViewHost {
    session: &raw const reovim_session_host,
    paths: &raw const reovim_session_path_host,
    view_flags: &raw const vop_flags,
    global_arguments: (&raw const global_alist).cast(),
    current_window: &raw mut curwin,
    current_buffer: &raw mut curbuf,
    did_lcd: &raw mut did_lcd,
    offsets: (&raw const reovim_view_offsets).cast(),
    tag_size: TAGGY_SIZE,
    find_buffer: reovim_view_find_buffer,
    mappings: reovim_view_mappings,
    options: reovim_view_options,
    fold_options: reovim_view_fold_options,
    folds: reovim_view_folds,
};

#[unsafe(no_mangle)]
pub static reovim_session_opens_host: OpensHost = OpensHost {
    views: &raw const reovim_session_view_host,
    globals: &raw const reovim_session_globals_host,
    first_buffer: (&raw const firstbuf).cast(),
    first_tab: (&raw const first_tabpage).cast(),
    current_tab: (&raw const curtab).cast(),
    first_window: &raw const firstwin,
    global_directory: (&raw const globaldir).cast(),
    show_tabline: &raw const p_stal,
    window_height: &raw const p_wh,
    window_width: &raw const p_wiw,
    short_messages: (&raw const p_shm).cast(),
    offsets: (&raw const reovim_opens_offsets).cast(),
    tab_index: reovim_session_tab_index,
};

#[unsafe(no_mangle)]
pub static reovim_session_write_host: WriteHost = WriteHost {
    opens: &raw const reovim_session_opens_host,
    argument_offsets: (&raw const reovim_write_offsets).cast(),
    commands: (&raw const reovim_write_commands).cast(),
    defaults: (&raw const reovim_write_defaults).cast(),
    highlight_search: &raw const p_hls,
    no_highlight_search: &raw const no_hlsearch,
    is_directory: os_isdir,
    mkdir: reovim_write_mkdir,
    open: reovim_write_open,
    dirname: os_dirname,
    chdir: reovim_write_chdir,
    file_directory: reovim_write_file_directory,
    shorten_names: reovim_write_shorten,
    close: fclose,
    error: reovim_write_error,
    set_session: reovim_write_set_session,
    post: reovim_write_post,
};

// C entry points of the retired `ex_session.c`.

/// `void ex_loadview(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument with a NUL-terminated `arg`.
#[unsafe(export_name = "ex_loadview")]
pub unsafe extern "C-unwind" fn c_ex_loadview(eap: *mut c_void) {
    unsafe {
        let arg = eap
            .cast::<u8>()
            .add(EXARG_ARG_OFFSET)
            .cast::<*const u8>()
            .read();
        reovim_ex_loadview(*arg, &raw const reovim_session_path_host);
    }
}

/// `void ex_mkrc(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_mkrc")]
pub unsafe extern "C-unwind" fn c_ex_mkrc(eap: *mut c_void) {
    unsafe { reovim_ex_mkrc(eap, &raw const reovim_session_write_host) }
}

/// `int put_eol(FILE *fd)`
///
/// # Safety
/// `fd` is a live writable `FILE` stream.
#[unsafe(export_name = "put_eol")]
pub unsafe extern "C" fn c_put_eol(fd: *mut c_void) -> i32 {
    unsafe { reovim_put_eol(fd) }
}

/// `int put_line(FILE *fd, char *s)`
///
/// # Safety
/// `fd` is a live writable `FILE` stream and `s` is NUL-terminated.
#[unsafe(export_name = "put_line")]
pub unsafe extern "C" fn c_put_line(fd: *mut c_void, s: *mut u8) -> i32 {
    unsafe { reovim_put_line(fd, s) }
}
