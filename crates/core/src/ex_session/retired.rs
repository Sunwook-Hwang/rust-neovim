//! Retired `ex_session.c` (REOVIM_RUST_CORE): its 4 C entry points, 6 host tables,
//! `did_lcd` state, offset/command/default arrays, and static C callbacks now live here.
#![allow(unused_imports, non_upper_case_globals, non_snake_case)]

use super::{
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

pub(super) use crate::foundations::memory_retired::reovim_allocation_host;
pub(super) use crate::value::typval_retired::reovim_value_host;
#[inline]
pub(super) unsafe fn home_replace_save(buf: *mut c_void, src: *const u8) -> *mut u8 {
    unsafe { crate::environment::home::home_replace_save_c(buf.cast_const().cast(), src) }
}
pub(super) use crate::value::mbyte::retired::utfc_ptr2len;
#[inline]
pub(super) unsafe fn alist_name(aep: *mut c_void) -> *mut u8 {
    unsafe { crate::arglist::retired::alist_name(aep.cast_const().cast()) }
}
pub(super) use crate::message::emsg;
pub(super) use crate::runtime::commands::do_source;
#[inline]
pub(super) unsafe extern "C" fn get_globvar_dict() -> *const Dict {
    unsafe {
        (crate::value::expression::evaluator::vars::get_globvar_dict())
            .cast_const()
            .cast()
    }
}
#[inline]
pub(super) unsafe fn buflist_findnr(nr: i32) -> *const c_void {
    unsafe {
        (crate::storage::buffer_retired::buflist_findnr(nr))
            .cast_const()
            .cast()
    }
}
pub(super) use crate::command::ex_docmd_retired::vim_mkdir_emsg;
pub(super) use crate::filesystem::reovim_os_isdir as os_isdir;
pub(super) use crate::value::window::retired::tabpage_index;
#[inline]
pub(super) unsafe fn open_exfile(fname: *mut u8, forceit: i32, mode: *const u8) -> *mut c_void {
    unsafe { crate::command::ex_docmd_retired::open_exfile(fname, forceit, mode.cast_mut().cast()) }
}
pub(super) use crate::filesystem::operations::reovim_os_dirname as os_dirname;
#[inline]
pub(super) unsafe fn vim_chdirfile(fname: *mut u8, trigger_autocmd: i32) -> i32 {
    unsafe { crate::paths::file_search::vim_chdirfile(fname.cast_const().cast(), trigger_autocmd) }
}
#[inline]
pub(super) unsafe fn apply_autocmds(
    event: i32,
    fname: *mut u8,
    fname_io: *mut u8,
    force: bool,
    buf: *mut c_void,
) -> bool {
    unsafe {
        crate::autocmd::apply_autocmds(
            event,
            fname.cast_const().cast(),
            fname_io.cast_const().cast(),
            force,
            buf,
        )
    }
}

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) static reovim_option_host: crate::options::OptionHost;
    pub(super) static hash_removed: u8;
    pub(super) fn vim_FullName(fname: *const u8, buf: *mut u8, len: usize, force: bool) -> i32;
    pub(super) fn add_pathsep(p: *mut u8) -> bool;
    pub(super) fn makemap(fd: *mut c_void, buf: *mut c_void) -> i32;
    pub(super) fn makeset(fd: *mut c_void, opt_flags: i32, local_only: bool) -> i32;
    pub(super) fn makefoldset(fd: *mut c_void) -> i32;
    pub(super) fn put_folds(fd: *mut c_void, wp: *mut c_void) -> i32;
    pub(super) fn shorten_fnames(force: bool);
    pub(super) fn fclose(stream: *mut c_void) -> i32;
    pub(super) fn set_vim_var_string(idx: i32, val: *const u8, len: isize);
}

/// `DOSO_NONE`
pub(super) const DOSO_NONE: i32 = 0;
/// `kCdCauseOther`
pub(super) const CD_CAUSE_OTHER: i32 = -1;
/// `VV_THIS_SESSION`
pub(super) const VV_THIS_SESSION: i32 = 7;
/// `EVENT_SESSIONWRITEPOST`
pub(super) const EVENT_SESSIONWRITEPOST: i32 = 99;
/// `offsetof(exarg_T, arg)`
pub(super) const EXARG_ARG_OFFSET: usize = 0;

/// Whether `:lcd` or `:tcd` was produced for a session (`static int did_lcd`).
pub(super) static mut did_lcd: i32 = 0;

#[repr(transparent)]
pub(super) struct ConstPtr(*const u8);
// SAFETY: pointers refer to immutable process-lifetime C string literals.
unsafe impl Sync for ConstPtr {}

pub(super) static reovim_session_path_offsets: [usize; 2] = [168, 160];

pub(super) static reovim_view_offsets: [usize; 19] = [
    776, 0, 224, 792, 784, 788, 10296, 10300, 9016, 0, 160, 768, 10172, 500, 136, 364, 140, 1108,
    384,
];

pub(super) static reovim_opens_offsets: [usize; 8] = [120, 136, 288, 304, 8, 8, 40, 16];

pub(super) static reovim_write_offsets: [usize; 3] = [64, 0, 76];

/// `CMD_mkview`, `CMD_mksession`, `CMD_mkvimrc`.
pub(super) static reovim_write_commands: [i32; 3] = [286, 283, 285];

/// `VIMRC_FILE`, `SESSION_FILE`, `EXRC_FILE`.
pub(super) static reovim_write_defaults: [ConstPtr; 3] = [
    ConstPtr(c".nvimrc".as_ptr().cast()),
    ConstPtr(c"Session.vim".as_ptr().cast()),
    ConstPtr(c".exrc".as_ptr().cast()),
];

// Static callbacks ported 1:1 from `ex_session.c`.

pub(super) unsafe extern "C-unwind" fn reovim_session_home(name: *const u8) -> *mut u8 {
    unsafe { home_replace_save(ptr::null_mut(), name) }
}

pub(super) unsafe extern "C" fn reovim_session_entry(entry: *mut c_void) -> *mut u8 {
    unsafe { alist_name(entry) }
}

pub(super) unsafe extern "C-unwind" fn reovim_session_full_name(
    fname: *const u8,
    buf: *mut u8,
    len: usize,
    force: bool,
) -> i32 {
    unsafe { vim_FullName(fname, buf, len, force) }
}

pub(super) unsafe extern "C-unwind" fn reovim_session_source(name: *const u8) -> i32 {
    unsafe { do_source(name.cast_mut(), false, DOSO_NONE, ptr::null_mut()) }
}

pub(super) unsafe extern "C-unwind" fn reovim_session_path_error(kind: i32, name: *const u8) {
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

pub(super) unsafe extern "C" fn reovim_view_find_buffer(number: i32) -> *const c_void {
    unsafe { buflist_findnr(number) }
}

pub(super) unsafe extern "C-unwind" fn reovim_view_mappings(
    file: *mut c_void,
    buffer: *const c_void,
) -> i32 {
    unsafe { makemap(file, buffer.cast_mut()) }
}

pub(super) unsafe extern "C-unwind" fn reovim_view_options(
    file: *mut c_void,
    flags: i32,
    local: bool,
) -> i32 {
    unsafe { makeset(file, flags, local) }
}

pub(super) unsafe extern "C-unwind" fn reovim_view_fold_options(file: *mut c_void) -> i32 {
    unsafe { makefoldset(file) }
}

pub(super) unsafe extern "C-unwind" fn reovim_view_folds(
    file: *mut c_void,
    window: *const c_void,
) -> i32 {
    unsafe { put_folds(file, window.cast_mut()) }
}

pub(super) unsafe extern "C" fn reovim_session_tab_index(tab: *const c_void) -> i32 {
    unsafe { tabpage_index(tab.cast_mut()) }
}

pub(super) unsafe extern "C-unwind" fn reovim_write_mkdir(name: *const u8, prot: i32) -> i32 {
    unsafe { vim_mkdir_emsg(name, prot) }
}

pub(super) unsafe extern "C-unwind" fn reovim_write_open(
    name: *const u8,
    force: i32,
) -> *mut c_void {
    unsafe { open_exfile(name.cast_mut(), force, c"wb".as_ptr().cast()) }
}

pub(super) unsafe extern "C-unwind" fn reovim_write_chdir(name: *const u8) -> i32 {
    unsafe { crate::filesystem::executable::os_chdir(name) }
}

pub(super) unsafe extern "C-unwind" fn reovim_write_file_directory(name: *const u8) -> i32 {
    unsafe { vim_chdirfile(name.cast_mut(), CD_CAUSE_OTHER) }
}

pub(super) unsafe extern "C-unwind" fn reovim_write_shorten() {
    unsafe { shorten_fnames(true) }
}

pub(super) unsafe extern "C-unwind" fn reovim_write_error(kind: i32) {
    unsafe {
        let msg = if kind == 0 {
            c"E459: Cannot go back to previous directory"
        } else {
            c"E80: Error while writing"
        };
        let _ = emsg(msg.as_ptr().cast());
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_write_set_session(name: *const u8) {
    unsafe { set_vim_var_string(VV_THIS_SESSION, name, -1) }
}

pub(super) unsafe extern "C-unwind" fn reovim_write_post(buffer: *mut c_void) {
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
unsafe impl Sync for PathHost {}
unsafe impl Sync for GlobalsHost {}
unsafe impl Sync for ViewHost {}
unsafe impl Sync for OpensHost {}
unsafe impl Sync for WriteHost {}

#[inline]
pub(crate) const fn ssop_flags_ptr() -> *const u32 {
    (&raw const crate::startup::globals_retired::ssop_flags).cast::<u32>()
}

#[inline]
pub(crate) unsafe fn ssop_flags() -> u32 {
    unsafe { *ssop_flags_ptr() }
}

#[inline]
pub(crate) unsafe fn topframe() -> *const c_void {
    unsafe { *(&raw const crate::startup::globals_retired::topframe).cast::<*const c_void>() }
}

#[inline]
pub(crate) unsafe fn rows() -> i32 {
    unsafe { *(&raw const crate::startup::globals_retired::Rows).cast::<i32>() }
}

#[inline]
pub(crate) unsafe fn columns() -> i32 {
    unsafe { *(&raw const crate::startup::globals_retired::Columns).cast::<i32>() }
}

#[unsafe(no_mangle)]
pub static reovim_session_path_host: PathHost = PathHost(0);

#[unsafe(no_mangle)]
pub static reovim_session_globals_host: GlobalsHost = GlobalsHost(0);

#[unsafe(no_mangle)]
pub static reovim_session_view_host: ViewHost = ViewHost(0);

#[unsafe(no_mangle)]
pub static reovim_session_opens_host: OpensHost = OpensHost(0);

#[unsafe(no_mangle)]
pub static reovim_session_write_host: WriteHost = WriteHost(0);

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
