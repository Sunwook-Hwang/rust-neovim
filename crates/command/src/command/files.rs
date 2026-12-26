//! Ex file read/recovery/edit and shada controllers borrow current Native storage.
use super::ranges::{Exarg, lines, live_buffer};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::option_text::OptionText;
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::{buf, win};
#[inline(always)]
fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_ex_file_ids.as_ptr()
}
const ALTERNATE_READ: u8 = 97;
use super::ranges::cur_buffer as buffer;
use crate::command::ex_cmds_retired::retired_check_fname as check_name;
use crate::storage::memline::native::ml_recover as recover;
fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_ex_file_ids[i]
}
pub(crate) fn reovim_ex_shada(e: &mut ExCommand<'_>) {
    let read = e.cmdidx == id(0) || e.cmdidx == id(1);
    let _default_shada = (reovim_base::option_values::SHADA.first_byte() == 0)
        .then(|| reovim_base::option_values::SHADA.override_with(OptionText::copy_of(b"'100")));
    // SAFETY: The argument is null or NUL-terminated.
    unsafe {
        if read {
            crate::upcalls_l8_l9::reovim_upcall_l8_shada_read_everything(
                e.arg,
                e.forceit != 0,
                false,
            );
        } else {
            super::ex_docmd_retired::shada_write_file(e.arg.cast(), e.forceit != 0);
        }
    }
}
pub(crate) fn reovim_ex_recover(e: &mut ExCommand<'_>) {
    reovim_base::editor_globals::set_recoverymode(true);
    let flags = i32::from(reovim_base::option_values::AUTOWRITEALL.get())
        | 2
        | if e.forceit != 0 { 4 } else { 0 }
        | 16;
    // SAFETY: The current buffer is live and the argument is NUL-terminated.
    let ready = unsafe {
        !super::ex_docmd_retired::check_changed(buffer(), flags)
            && (e.arg().is_empty()
                || crate::value::window::frame::direct::setfname(
                    crate::value::window::host::curbuf_live_mut(),
                    Some(e.arg_cstr()),
                    None,
                    true,
                ) == 1)
    };
    if ready {
        recover(true);
    }
    reovim_base::editor_globals::set_recoverymode(false);
}
pub(crate) fn reovim_ex_read(e: &mut ExCommand<'_>) {
    let empty = live_buffer().has_no_lines();
    if e.usefilter != 0 {
        super::ex_docmd_retired::do_bang(1, e, false, false, true);
        return;
    }
    // SAFETY: The range check kept `line2` inside the buffer.
    if super::ex_docmd_retired::u_save(e.line2, e.line2 + 1) == 0 {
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
        if !e.arg().is_empty() && reovim_base::option_values::CPOPTIONS.has_flag(ALTERNATE_READ) {
            super::ex_docmd_retired::setaltfname(
                (!e.arg.is_null()).then(|| core::ffi::CStr::from_ptr(e.arg.cast())),
                (!e.arg.is_null()).then(|| core::ffi::CStr::from_ptr(e.arg.cast())),
                1,
            );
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
    let is_empty = crate::storage::memline::with_buf_line(live_buffer(), lnum, |bytes| {
        bytes.first().copied().unwrap_or(0) == 0
    });
    if is_empty && super::ex_docmd_retired::u_savedel(lnum, 1) == 1 {
        super::ex_docmd_retired::ml_delete(lnum);
        let mut win = crate::value::window::host::curwin_live_mut().expect("curwin is non-null");
        let mut pos = win.read(win::CURSOR);
        if pos.line > 1 && pos.line >= lnum {
            pos.line -= 1;
            win.write(win::CURSOR, pos);
        }
        super::ex_docmd_retired::deleted_lines_mark(lnum, 1);
    }
}
/// Returns whether `name` refers to a file other than the current buffer.
fn is_other_file(name: Option<&CStr>) -> bool {
    let Some(name) = name else {
        return true;
    };
    if name.to_bytes().is_empty() {
        return false;
    }
    let buf_ref = live_buffer();
    if !buf_ref.read(buf::FILE_ID_VALID)
        && let Some(short) = buf_ref
            .read_cstr(buf::SFNAME)
            .filter(|short| !short.is_empty())
    {
        return !crate::paths::native::same_name(name, short);
    }
    crate::value::window::otherfile_buf(
        crate::value::window::host::curbuf_live(),
        Some(name),
        None,
        false,
    )
}
pub(crate) fn reovim_ex_edit(e: &mut ExCommand<'_>) {
    let filename = (e.cmdidx != id(2) && !e.arg.is_null()).then(|| e.arg_cstr());
    if e.cmdidx != id(3)
        && e.cmdidx != id(4)
        && is_other_file(filename)
        && !super::ex_docmd_retired::check_can_set_curbuf_forceit(e.forceit)
    {
        return;
    }
    if e.cmdidx == id(5)
        && e.arg().is_empty()
        && live_buffer().has_type(reovim_base::typed_refs::BufferTypeKind::Prompt)
    {
        crate::message::emsg_cstr(c"cannot :edit a prompt buffer");
        return;
    }
    super::editing::edit_command(e, ptr::null_mut());
}
pub(crate) fn reovim_ex_swapname(_e: &mut ExCommand<'_>) {
    // A copy: the message may run editor code, which may close the memfile.
    let name = crate::storage::memline::buffer_file(&live_buffer())
        .and_then(|file| file.name())
        .map(CStr::to_owned);
    match name {
        Some(name) => {
            crate::message::msg_cstr(&name, 0);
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
