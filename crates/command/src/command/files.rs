//! Ex file read/recovery/edit and shada controllers borrow current Native storage.
use super::{
    operations::cursor,
    ranges::{Exarg, lines, read},
};
use core::{ffi::c_void, ptr};
#[inline(always)]
fn offsets() -> *const usize {
    super::ex_docmd_retired::reovim_ex_file_offsets.as_ptr()
}
#[inline(always)]
fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_ex_file_ids.as_ptr()
}
#[inline(always)]
fn shada() -> *mut *mut u8 {
    crate::startup::globals_retired::p_shada
        .get()
        .cast::<*mut u8>()
}
#[inline(always)]
fn recovery() -> *mut bool {
    crate::startup::globals_retired::recoverymode
        .get()
        .cast::<bool>()
}
#[inline(always)]
fn autowrite() -> *const i32 {
    crate::startup::globals_retired::p_awa
        .get()
        .cast_const()
        .cast::<i32>()
}
#[inline(always)]
fn exmode() -> *const bool {
    crate::startup::globals_retired::exmode_active
        .get()
        .cast_const()
        .cast::<bool>()
}
#[inline(always)]
fn cpoptions() -> *const *mut u8 {
    crate::startup::globals_retired::p_cpo
        .get()
        .cast_const()
        .cast::<*mut u8>()
}
const ALTERNATE_READ: u8 = 97;
#[inline(always)]
fn pressed_return() -> *mut bool {
    super::ex_docmd_retired::ex_pressedreturn.get()
}
#[inline(always)]
unsafe fn recover(checkext: bool) {
    unsafe { crate::storage::memline::native::ml_recover(checkext) }
}
#[inline(always)]
unsafe fn check_name() -> i32 {
    unsafe { crate::command::ex_cmds_retired::retired_check_fname() }
}
#[inline(always)]
unsafe fn line(lnum: i32) -> *mut u8 {
    unsafe { crate::storage::memline::native::ml_get(lnum) }
}
unsafe fn field<T: Copy>(p: *mut c_void, i: usize) -> T {
    unsafe { *p.cast::<u8>().add(*offsets().add(i)).cast::<T>() }
}
unsafe fn buffer() -> *mut c_void {
    unsafe { *super::ranges::buffer() }
}
unsafe fn id(i: usize) -> i32 {
    unsafe { *ids().add(i) }
}
unsafe fn contains(mut p: *const u8, b: u8) -> bool {
    unsafe {
        while *p != 0 {
            if *p == b {
                return true;
            }
            p = p.add(1);
        }
        false
    }
}
/// # Safety
/// Shada option is restored after Native read/write callbacks using original snapshot semantics.
pub unsafe extern "C-unwind" fn reovim_ex_shada(e: *mut Exarg) {
    unsafe {
        let saved = *shada();
        if **shada() == 0 {
            *shada() = c"'100".as_ptr().cast_mut().cast();
        }
        if (*e).cmdidx == id(0) || (*e).cmdidx == id(1) {
            crate::upcalls_l8_l9::reovim_upcall_l8_shada_read_everything(
                (*e).arg,
                (*e).forceit != 0,
                false,
            );
        } else {
            super::ex_docmd_retired::shada_write_file((*e).arg, (*e).forceit != 0);
        }
        *shada() = saved;
    }
}
/// # Safety
/// Recovery/current buffer globals are reread across change/name/recovery callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_recover(e: *mut Exarg) {
    unsafe {
        *recovery() = true;
        let flags =
            if *autowrite() != 0 { 1 } else { 0 } | 2 | if (*e).forceit != 0 { 4 } else { 0 } | 16;
        if !super::ex_docmd_retired::check_changed(buffer(), flags)
            && (*(*e).arg == 0
                || crate::value::window::frame::direct::setfname(
                    buffer(),
                    (*e).arg,
                    ptr::null_mut(),
                    true,
                ) == 1)
        {
            recover(true);
        }
        *recovery() = false;
    }
}
/// # Safety
/// File/undo/line services retain Native reentry and returned buffer lifetime contracts.
pub unsafe extern "C-unwind" fn reovim_ex_read(e: *mut Exarg) {
    unsafe {
        let empty = field::<i32>(buffer(), 0) & id(6) != 0;
        if (*e).usefilter != 0 {
            super::ex_docmd_retired::do_bang(1, e, false, false, true);
            return;
        }
        if super::ex_docmd_retired::u_save((*e).line2, (*e).line2 + 1) == 0 {
            return;
        }
        let result = if *(*e).arg == 0 {
            if check_name() == 0 {
                return;
            }
            crate::fileio::read::readfile(
                field(buffer(), 1),
                field(buffer(), 2),
                (*e).line2,
                0,
                i32::MAX,
                e,
                0,
                false,
            )
        } else {
            if contains(*cpoptions(), ALTERNATE_READ) {
                super::ex_docmd_retired::setaltfname((*e).arg, (*e).arg, 1);
            }
            crate::fileio::read::readfile(
                (*e).arg,
                ptr::null_mut(),
                (*e).line2,
                0,
                i32::MAX,
                e,
                0,
                false,
            )
        };
        if result != 1 {
            if !crate::ex_eval::aborting() {
                crate::message::semsg_fmt(
                    c"E484: Can't open file %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str((*e).arg)],
                );
            }
        } else {
            if empty && *exmode() {
                let lnum = if (*e).line2 == 0 { lines() } else { 1 };
                if *line(lnum) == 0 && super::ex_docmd_retired::u_savedel(lnum, 1) == 1 {
                    super::ex_docmd_retired::ml_delete(lnum);
                    let p = cursor();
                    if (*p).line > 1 && (*p).line >= lnum {
                        (*p).line -= 1;
                    }
                    super::ex_docmd_retired::deleted_lines_mark(lnum, 1);
                }
            }
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(id(7));
        }
    }
}
/// # Safety
/// Native filename/file-id storage is borrowed without ownership transfer.
pub unsafe extern "C" fn reovim_ex_other_file(number: i32, name: *mut u8) -> bool {
    unsafe {
        if number != 0 {
            return number != read::<i32>(buffer(), 3);
        }
        if name.is_null() {
            return true;
        }
        if *name == 0 {
            return false;
        }
        let short = field::<*mut u8>(buffer(), 4);
        if !field::<bool>(buffer(), 5) && !short.is_null() && *short != 0 {
            return super::ex_docmd_retired::path_fnamecmp(name, short) != 0;
        }
        super::ex_docmd_retired::otherfile(name)
    }
}
/// # Safety
/// Exarg and current buffer are reacquired after lock/prompt checks before editing.
pub unsafe extern "C-unwind" fn reovim_ex_edit(e: *mut Exarg) {
    unsafe {
        let filename = if (*e).cmdidx == id(2) {
            ptr::null_mut()
        } else {
            (*e).arg
        };
        if (*e).cmdidx != id(3)
            && (*e).cmdidx != id(4)
            && reovim_ex_other_file(0, filename)
            && !super::ex_docmd_retired::check_can_set_curbuf_forceit((*e).forceit)
        {
            return;
        }
        if super::ex_docmd_retired::bt_prompt(buffer()) && (*e).cmdidx == id(5) && *(*e).arg == 0 {
            crate::message::emsg(c"cannot :edit a prompt buffer".as_ptr().cast());
            return;
        }
        super::ex_docmd_retired::do_exedit(e, ptr::null_mut());
    }
}
/// # Safety
/// Swap storage is borrowed only for the message callback.
pub unsafe extern "C-unwind" fn reovim_ex_swapname(_e: *mut Exarg) {
    unsafe {
        let m = read::<*mut c_void>(buffer(), 2);
        if m.is_null() || field::<*mut u8>(m, 3).is_null() {
            crate::message::smsg_bytes(0, b"No swap file");
        } else {
            crate::command::ex_docmd_retired::msg(field(m, 3), 0);
        }
    }
}
/// # Safety
/// Exposes the Native pressed-return flag.
pub unsafe extern "C" fn reovim_get_pressedreturn() -> bool {
    unsafe { *pressed_return() }
}
/// # Safety
/// Exposes the writable Native pressed-return flag.
pub unsafe extern "C" fn reovim_set_pressedreturn(value: bool) {
    unsafe {
        *pressed_return() = value;
    }
}
