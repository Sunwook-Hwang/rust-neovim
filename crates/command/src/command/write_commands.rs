//! File naming, write dispatch and buffer transition policy live in Rust.
use super::{
    buffer_commands::{reovim_cmd_autowrite, reovim_cmd_dialog_changed},
    operations::cursor,
    ranges::{Exarg, lines},
};
use crate::allocation::reovim_xfree;
use core::{ffi::c_void, ptr};
enum WriteError {
    SecureMode,
    Sandbox,
    NotWritable(*const u8),
    WriteDisabled,
    BufferDeleted(*const u8),
    InvalidArgument,
}

fn write_error(err: WriteError) {
    // SAFETY: Static error strings are NUL-terminated; caller guarantees any embedded C-string pointer is valid.
    unsafe {
        match err {
            WriteError::SecureMode => {
                crate::message::emsg(
                    c"E12: Command not allowed in secure mode in current dir or tag search"
                        .as_ptr()
                        .cast(),
                );
            }
            WriteError::Sandbox => {
                crate::message::emsg(c"E48: Not allowed in sandbox".as_ptr().cast());
            }
            WriteError::NotWritable(name) => {
                crate::message::semsg_fmt(
                    c"E503: \"%s\" is not a file or writable device"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            WriteError::WriteDisabled => {
                crate::message::emsg(
                    c"E142: File not written: Writing is disabled by 'write' option"
                        .as_ptr()
                        .cast(),
                );
            }
            WriteError::BufferDeleted(name) => {
                crate::message::semsg_fmt(
                    c"E143: Autocommands unexpectedly deleted new buffer %s"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            WriteError::InvalidArgument => {
                crate::message::emsg(c"E474: Invalid argument".as_ptr().cast());
            }
        }
    }
}
fn id(i: usize) -> i32 {
    super::ex_cmds_retired::reovim_write_ids[i]
}
use super::ranges::cur_buffer as buf;
use super::ranges::cur_window as win;
/// # Safety
/// Host globals and callbacks must retain Native lifetimes across error reporting.
pub extern "C-unwind" fn reovim_write_secure() -> bool {
    // SAFETY: Main-thread secure/sandbox globals are initialized.
    unsafe {
        if *super::ex_cmds_retired::write_native::secure() != 0 {
            *super::ex_cmds_retired::write_native::secure() = 2;
            write_error(WriteError::SecureMode);
            return true;
        }
        if *super::ex_cmds_retired::write_native::sandbox() != 0 {
            write_error(WriteError::Sandbox);
            return true;
        }
        false
    }
}
/// # Safety
/// Name is a terminated Native path, borrowed by the filesystem and message services.
pub(crate) unsafe extern "C-unwind" fn reovim_write_writable(name: *const u8) -> i32 {
    // SAFETY: Caller supplies a valid NUL-terminated path pointer.
    unsafe {
        if crate::filesystem::executable::reovim_os_nodetype(name) == id(0) {
            write_error(WriteError::NotWritable(name));
            0
        } else {
            1
        }
    }
}
/// # Safety
/// Host refers to live writing options and error services.
pub(crate) fn reovim_write_disabled() -> bool {
    // SAFETY: Main-thread write-option global is initialized.
    unsafe {
        if *super::buffer_commands::write() != 0 {
            return false;
        }
        write_error(WriteError::WriteDisabled);
        true
    }
}
/// # Safety
/// Name is owned by the Native allocator and consumed exactly once.
pub(crate) unsafe extern "C-unwind" fn reovim_write_deleted(name: *mut u8) {
    // SAFETY: Caller transfers ownership of `name` (or null) on the editor main thread.
    unsafe {
        write_error(WriteError::BufferDeleted(if name.is_null() {
            c"".as_ptr().cast()
        } else {
            name
        }));
        reovim_xfree(name.cast());
        (*super::ex_cmds_retired::write_native::new_buffer()).buffer = ptr::null_mut();
        (*super::ex_cmds_retired::write_native::new_buffer()).free_count = 0;
    }
}
/// # Safety
/// Exarg and name are valid for the synchronous filesystem callback.
pub(crate) unsafe extern "C-unwind" fn reovim_write_mkdir(e: *mut Exarg, name: *mut u8) -> i32 {
    // SAFETY: `e` is a valid `Exarg*` and `name` is a NUL-terminated path.
    unsafe {
        i32::from(
            (*e).mkdir_p == 0 || crate::filesystem::operations::os_file_mkdir(name, 0o755) >= 0,
        )
    }
}
/// # Safety
/// Buffer fields are re-read after Native services that may reenter the editor.
pub(crate) fn reovim_ex_update(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:update`.
    unsafe {
        let full_name = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf())
            .read(reovim_state::typed_refs::buf::FULL_NAME);
        if crate::storage::undo::reovim_undo_current_changed()
            || (!crate::value::window::bt_nofilename(buf())
                && !full_name.is_null()
                && !crate::filesystem::os_path_exists(full_name))
        {
            super::write_controller::reovim_do_write(e);
        }
    }
}
/// # Safety
/// Exarg is mutable and all line counts come from the live current buffer.
pub(crate) fn reovim_ex_write(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:write`.
    unsafe {
        if (*e).cmdidx == id(1) {
            (*e).line1 = 1;
            (*e).line2 = lines();
        }
        if (*e).usefilter != 0 {
            super::shell_controller::reovim_do_bang(1, e, false, true, false);
        } else {
            super::write_controller::reovim_do_write(e);
        }
    }
}
/// # Safety
/// Command has a second character, as required by the Native command table.
pub(crate) fn reovim_ex_wnext(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:wnext`/`:wprevious`.
    unsafe {
        let index = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
            .read(reovim_state::typed_refs::win::ARG_INDEX);
        let next = if *(*e).cmd.add(1) == b'n' {
            index.wrapping_add((*e).line2)
        } else {
            index.wrapping_sub((*e).line2)
        };
        (*e).line1 = 1;
        (*e).line2 = lines();
        if super::write_controller::reovim_do_write(e) != 0 {
            super::ex_cmds_retired::do_argfile(e, next);
        }
    }
}
/// # Safety
/// Name and buffer ownership follow Native setfname/autocommand reentry contracts.
pub unsafe extern "C-unwind" fn reovim_write_rename(name: *mut u8) -> i32 {
    // SAFETY: `name` is a NUL-terminated path pointer and `curbuf`/`curwin` are live.
    unsafe {
        let original = buf();
        crate::autocmd::apply_autocmds(id(2), ptr::null(), ptr::null(), false, buf());
        if original != buf() || crate::ex_eval::aborting() {
            return 0;
        }
        let cur = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf());
        let full = cur.read(reovim_state::typed_refs::buf::FULL_NAME);
        let short = cur.read(reovim_state::typed_refs::buf::SFNAME);
        let display = cur.read(reovim_state::typed_refs::buf::FNAME);
        cur.write(reovim_state::typed_refs::buf::FULL_NAME, ptr::null_mut());
        cur.write(reovim_state::typed_refs::buf::SFNAME, ptr::null_mut());
        if crate::value::window::frame::direct::setfname(buf(), name, ptr::null_mut(), true) == 0 {
            let cur = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf());
            cur.write(reovim_state::typed_refs::buf::FULL_NAME, full);
            cur.write(reovim_state::typed_refs::buf::SFNAME, short);
            return 0;
        }
        let cur = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf());
        let flags = cur.read(reovim_state::typed_refs::buf::FLAGS);
        cur.write(reovim_state::typed_refs::buf::FLAGS, flags | id(4));
        if !display.is_null() && *display != 0 {
            let old = crate::value::window::frame::direct::buflist_new(
                full,
                display,
                (*cursor()).line,
                0,
            );
            if !old.is_null() && *super::buffer_commands::modifier_flags() & id(5) == 0 {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win()).write(
                    reovim_state::typed_refs::win::ALT_FNUM,
                    reovim_state::typed_refs::BufferRef::from_raw_unchecked(old)
                        .read(reovim_state::typed_refs::buf::NUMBER),
                );
            }
        }
        reovim_xfree(full.cast());
        reovim_xfree(short.cast());
        crate::autocmd::apply_autocmds(id(3), ptr::null(), ptr::null(), false, buf());
        crate::value::window::frame::direct::do_autochdir();
        1
    }
}
/// # Safety
/// Exarg strings and live current buffer fields retain Native command lifetimes.
pub(crate) fn reovim_ex_file(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:file`.
    unsafe {
        if (*e).addr_count > 0 && (*(*e).arg != 0 || (*e).line2 > 0 || (*e).addr_count > 1) {
            write_error(WriteError::InvalidArgument);
            return;
        }
        if *(*e).arg != 0 || (*e).addr_count == 1 {
            if reovim_write_rename((*e).arg) == 0 {
                return;
            }
            reovim_base::editor_globals::set_redraw_tabline(true);
        }
        if *(*e).arg == 0 || !super::ex_cmds_retired::shortmess(id(6)) {
            super::ex_cmds_retired::fileinfo(0, 0, (*e).forceit != 0);
        }
    }
}
/// # Safety
/// Expanded filenames are owned by the Native allocator and editor callbacks may replace buffer/window.
pub(crate) unsafe extern "C-unwind" fn reovim_write_getfile(
    number: i32,
    mut full: *mut u8,
    mut short: *mut u8,
    set_mark: bool,
    line: i32,
    force: bool,
) -> i32 {
    // SAFETY: `full`/`short` are null or NUL-terminated paths and `curbuf`/`curwin` are live.
    unsafe {
        if !super::ex_cmds_retired::check_can_set_curbuf_forceit(i32::from(force))
            || crate::value::window::host::text_locked()
            || super::ex_cmds_retired::curbuf_locked()
        {
            return id(7);
        }
        let mut owned = ptr::null_mut();
        let other = if number == 0 {
            super::ex_cmds_retired::fname_expand(buf(), &mut full, &mut short);
            owned = full;
            crate::storage::buffer_retired::otherfile(full)
        } else {
            number
                != reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf())
                    .read(reovim_state::typed_refs::buf::NUMBER)
        };
        if other {
            *super::buffer_commands::no_wait() += 1;
        }
        if other
            && !force
            && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf())
                .read(reovim_state::typed_refs::buf::WINDOWS)
                == 1
            && !super::ex_cmds_retired::buf_hide(buf())
            && crate::storage::undo::reovim_undo_current_changed()
            && reovim_cmd_autowrite(buf(), force) == 0
        {
            if *super::buffer_commands::confirm() != 0 && *super::buffer_commands::write() != 0 {
                reovim_cmd_dialog_changed(buf(), false);
            }
            if crate::storage::undo::reovim_undo_current_changed() {
                *super::buffer_commands::no_wait() -= 1;
                super::ex_cmds_retired::no_write_message();
                reovim_xfree(owned.cast());
                return id(8);
            }
        }
        if other {
            *super::buffer_commands::no_wait() -= 1;
        }
        if set_mark {
            crate::command::ex_docmd_retired::setpcmark();
        }
        let result = if !other {
            if line != 0 {
                (*cursor()).line = line;
            }
            super::ex_cmds_retired::check_cursor_lnum(win());
            crate::command::ex_docmd_retired::beginline(id(11));
            id(9)
        } else {
            let flags = if super::ex_cmds_retired::buf_hide(buf()) {
                id(12)
            } else {
                0
            } + if force { id(13) } else { 0 };
            if super::file_edit::do_ecmd(number, full, short, ptr::null_mut(), line, flags, win())
                == 1
            {
                id(10)
            } else {
                id(7)
            }
        };
        reovim_xfree(owned.cast());
        result
    }
}
