//! Ex file read/recovery/edit and shada controllers borrow current Native storage.
use super::{
    operations::cursor,
    ranges::{Exarg, lines, live_buffer},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::buf;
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
fn autowrite() -> i32 {
    crate::startup::globals_retired::p_awa.int(0)
}
#[inline(always)]
fn cpoptions() -> *const *mut u8 {
    crate::startup::globals_retired::p_cpo
        .get()
        .cast_const()
        .cast::<*mut u8>()
}
const ALTERNATE_READ: u8 = 97;
use super::ranges::cur_buffer as buffer;
use crate::command::ex_cmds_retired::retired_check_fname as check_name;
use crate::storage::memline::native::ml_get as line;
use crate::storage::memline::native::ml_recover as recover;
fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_ex_file_ids[i]
}
pub(crate) fn reovim_ex_shada(e: &mut ExCommand<'_>) {
    let read = e.cmdidx == id(0) || e.cmdidx == id(1);
    // SAFETY: 'shada' holds NUL-terminated text, and gets its own text back before the return; the
    // argument is null or NUL-terminated.
    unsafe {
        let saved = *shada();
        if *saved == 0 {
            *shada() = c"'100".as_ptr().cast_mut().cast();
        }
        if read {
            crate::upcalls_l8_l9::reovim_upcall_l8_shada_read_everything(
                e.arg,
                e.forceit != 0,
                false,
            );
        } else {
            super::ex_docmd_retired::shada_write_file(e.arg.cast(), e.forceit != 0);
        }
        *shada() = saved;
    }
}
pub(crate) fn reovim_ex_recover(e: &mut ExCommand<'_>) {
    reovim_base::editor_globals::set_recoverymode(true);
    let flags = i32::from(autowrite() != 0) | 2 | if e.forceit != 0 { 4 } else { 0 } | 16;
    // SAFETY: The current buffer is live and the argument is NUL-terminated.
    let ready = unsafe {
        !super::ex_docmd_retired::check_changed(buffer(), flags)
            && (e.arg().is_empty()
                || crate::value::window::frame::direct::setfname(
                    buffer(),
                    e.arg,
                    ptr::null_mut(),
                    true,
                ) == 1)
    };
    if ready {
        recover(true);
    }
    reovim_base::editor_globals::set_recoverymode(false);
}
pub(crate) fn reovim_ex_read(e: &mut ExCommand<'_>) {
    let empty = live_buffer().read(buf::MLFLAGS) & id(6) != 0;
    if e.usefilter != 0 {
        // SAFETY: `e` is the running command.
        unsafe { super::ex_docmd_retired::do_bang(1, e.as_mut_ptr(), false, false, true) };
        return;
    }
    // SAFETY: The range check kept `line2` inside the buffer.
    if unsafe { super::ex_docmd_retired::u_save(e.line2, e.line2 + 1) } == 0 {
        return;
    }
    let (full, short) = if e.arg().is_empty() {
        if check_name() == 0 {
            return;
        }
        let current = live_buffer();
        (current.read(buf::FULL_NAME), current.read(buf::FNAME))
    } else {
        (e.arg, ptr::null_mut())
    };
    // SAFETY: 'cpoptions', the argument and the buffer names are NUL-terminated, and `e` is the
    // running command.
    let result = unsafe {
        if !e.arg().is_empty()
            && core::ffi::CStr::from_ptr((*cpoptions()).cast())
                .to_bytes()
                .contains(&ALTERNATE_READ)
        {
            super::ex_docmd_retired::setaltfname(e.arg, e.arg, 1);
        }
        crate::fileio::read::readfile(full, short, e.line2, 0, i32::MAX, e.as_mut_ptr(), 0, false)
    };
    if result != 1 {
        if !crate::ex_eval::aborting() {
            super::services::emsg_with_arg(b"E484: Can't open file ", e.arg(), b"");
        }
        return;
    }
    if empty && reovim_base::editor_globals::exmode_active() {
        delete_former_empty_line(if e.line2 == 0 { lines() } else { 1 });
    }
    crate::upcalls_ui::reovim_upcall_l6s_redraw_curbuf_later(id(7));
}
/// Drops the one line an empty buffer had before `:read` in Ex mode, if it is still empty.
fn delete_former_empty_line(lnum: i32) {
    // SAFETY: `lnum` is a line of the current buffer, whose text is NUL-terminated, and the
    // cursor is the one of the current window.
    unsafe {
        if *line(lnum) == 0 && super::ex_docmd_retired::u_savedel(lnum, 1) == 1 {
            super::ex_docmd_retired::ml_delete(lnum);
            let p = cursor();
            if (*p).line > 1 && (*p).line >= lnum {
                (*p).line -= 1;
            }
            super::ex_docmd_retired::deleted_lines_mark(lnum, 1);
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
                != crate::command::ranges::live_buffer()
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
pub(crate) fn reovim_ex_edit(e: &mut ExCommand<'_>) {
    let filename = if e.cmdidx == id(2) {
        ptr::null_mut()
    } else {
        e.arg
    };
    // SAFETY: `filename` is null or the NUL-terminated argument.
    if e.cmdidx != id(3)
        && e.cmdidx != id(4)
        && unsafe { reovim_ex_other_file(0, filename) }
        && !super::ex_docmd_retired::check_can_set_curbuf_forceit(e.forceit)
    {
        return;
    }
    // SAFETY: The current buffer is live.
    if e.cmdidx == id(5)
        && e.arg().is_empty()
        && unsafe { super::ex_docmd_retired::bt_prompt(buffer()) }
    {
        crate::message::emsg_cstr(c"cannot :edit a prompt buffer");
        return;
    }
    super::editing::edit_command(e, ptr::null_mut());
}
pub(crate) fn reovim_ex_swapname(_e: &mut ExCommand<'_>) {
    let memfile = live_buffer().read(buf::MEMFILE).cast::<*const u8>();
    // SAFETY: A memfile starts with its file name, which is null or NUL-terminated.
    let name = unsafe {
        memfile
            .as_ref()
            .and_then(|name| name.as_ref())
            .map(|name| CStr::from_ptr(ptr::from_ref(name).cast()))
    };
    match name {
        Some(name) => {
            crate::message::msg_cstr(name, 0);
        }
        None => {
            crate::message::smsg_bytes(0, b"No swap file");
        }
    }
}
pub extern "C" fn reovim_get_pressedreturn() -> bool {
    super::ex_docmd_retired::ex_pressedreturn()
}
pub extern "C" fn reovim_set_pressedreturn(value: bool) {
    super::ex_docmd_retired::set_ex_pressedreturn(value);
}
