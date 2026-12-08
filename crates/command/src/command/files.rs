//! Ex file read/recovery/edit and shada controllers borrow current Native storage.
use super::{
    operations::cursor,
    ranges::{Exarg, lines},
};
use core::{ffi::c_void, ptr};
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
fn cpoptions() -> *const *mut u8 {
    crate::startup::globals_retired::p_cpo
        .get()
        .cast_const()
        .cast::<*mut u8>()
}
const ALTERNATE_READ: u8 = 97;
#[inline(always)]
fn pressed_return() -> *mut bool {
    super::ex_docmd_retired::ex_pressedreturn_ptr()
}
use super::ranges::cur_buffer as buffer;
use crate::command::ex_cmds_retired::retired_check_fname as check_name;
use crate::storage::memline::native::ml_get as line;
use crate::storage::memline::native::ml_recover as recover;
fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_ex_file_ids[i]
}
pub(crate) extern "C-unwind" fn reovim_ex_shada(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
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
            super::ex_docmd_retired::shada_write_file((*e).arg.cast(), (*e).forceit != 0);
        }
        *shada() = saved;
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_recover(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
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
pub(crate) extern "C-unwind" fn reovim_ex_read(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let empty = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer())
            .read(reovim_state::typed_refs::buf::MLFLAGS)
            & id(6)
            != 0;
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
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer())
                    .read(reovim_state::typed_refs::buf::FULL_NAME),
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer())
                    .read(reovim_state::typed_refs::buf::FNAME),
                (*e).line2,
                0,
                i32::MAX,
                e,
                0,
                false,
            )
        } else {
            if core::ffi::CStr::from_ptr((*cpoptions()).cast())
                .to_bytes()
                .contains(&ALTERNATE_READ)
            {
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
            if empty && reovim_base::editor_globals::exmode_active() {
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
    // SAFETY: `name` is null or NUL-terminated, and main-thread `curbuf` is initialized.
    unsafe {
        if number != 0 {
            return number
                != reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer())
                    .read(reovim_state::typed_refs::buf::NUMBER);
        }
        if name.is_null() {
            return true;
        }
        if *name == 0 {
            return false;
        }
        let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer());
        let short = buf_ref.read(reovim_state::typed_refs::buf::SFNAME);
        if !buf_ref.read(reovim_state::typed_refs::buf::FILE_ID_VALID)
            && !short.is_null()
            && *short != 0
        {
            return super::ex_docmd_retired::path_fnamecmp(name, short) != 0;
        }
        super::ex_docmd_retired::otherfile(name)
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_edit(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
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
pub(crate) extern "C-unwind" fn reovim_ex_swapname(_e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let m = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer())
            .read(reovim_state::typed_refs::buf::MEMFILE);
        if m.is_null() || (*m.cast::<*mut u8>()).is_null() {
            crate::message::smsg_bytes(0, b"No swap file");
        } else {
            crate::command::ex_docmd_retired::msg(*m.cast::<*mut u8>(), 0);
        }
    }
}
pub extern "C" fn reovim_get_pressedreturn() -> bool {
    // SAFETY: Reads the editor-thread pressed-return flag.
    unsafe { *pressed_return() }
}
pub extern "C" fn reovim_set_pressedreturn(value: bool) {
    // SAFETY: Writes the editor-thread pressed-return flag.
    unsafe {
        *pressed_return() = value;
    }
}
