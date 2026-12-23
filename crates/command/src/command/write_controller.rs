//! Full write/saveas, overwrite, readonly and write-all controllers.
use super::{
    buffer_commands::{BufferReference, reovim_cmd_check_filename, reovim_cmd_write_all},
    display::reovim_not_exiting,
    ex_cmds_retired::write_controller_native as native,
    lifecycle::reovim_cmd_before_quit_all,
    ranges::lines,
    write_commands::{make_parent_dir, reovim_write_disabled, reovim_write_writable},
};
use crate::allocation::reovim_xfree;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::{LiveBuffer, buf};
fn write_ctrl_error(kind: i32, text: *const u8, number: i64) {
    // SAFETY: Static format strings are NUL-terminated; `text` is valid when required by `kind`.
    unsafe {
        match kind {
            0 => {
                crate::message::emsg(
                    c"E45: 'readonly' option is set (add ! to override)"
                        .as_ptr()
                        .cast(),
                );
            }
            1 => {
                crate::message::semsg_fmt(
                    c"E505: \"%s\" is read-only (add ! to override)"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            2 => {
                crate::message::semsg_fmt(
                    c"E17: \"%s\" is a directory".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            3 => {
                crate::message::emsg(c"E13: File exists (add ! to override)".as_ptr().cast());
            }
            4 => {
                crate::message::semsg_fmt(
                    c"E768: Swap file exists: %s (:silent! overrides)"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            5 => {
                crate::message::emsg(c"E471: Argument required".as_ptr().cast());
            }
            6 => {
                crate::message::emsg(c"E139: File is loaded in another buffer".as_ptr().cast());
            }
            7 => {
                crate::message::emsg(c"E140: Use ! to write partial buffer".as_ptr().cast());
            }
            _ => {
                crate::message::semsg_fmt(
                    c"E141: No file name for buffer %lld".as_ptr().cast(),
                    &[crate::message::FormatArg::Unsigned(number as u64)],
                );
            }
        }
    }
}
fn prompt_text(kind: i32) -> *mut u8 {
    let s = match kind {
        0 => c"Overwrite existing file \"%s\"?",
        1 => c"Swap file \"%s\" exists, overwrite anyway?",
        2 => c"'readonly' option is set for \"%s\".\nDo you wish to write anyway?",
        3 => c"File permissions of \"%s\" are read-only.\nIt may still be possible to write it.\nDo you wish to try?",
        _ => c"Write partial file?",
    };
    s.as_ptr().cast_mut().cast()
}
fn confirm_dialog(text: *mut u8) -> i32 {
    // SAFETY: `text` is a valid NUL-terminated dialog prompt string on the editor main thread.
    unsafe { crate::message::reovim_vim_dialog_yesno(0, ptr::null_mut(), text, 2) }
}
use native::id;
fn confirmed() -> bool {
    reovim_base::option_values::CONFIRM.get()
        || super::buffer_commands::modifier_flags() & id(0) != 0
}
fn prompt(kind: i32, name: *mut u8) -> bool {
    // SAFETY: `storage` holds 1000 writable bytes for `dialog_msg` and `confirm_dialog`.
    unsafe {
        let mut storage = [0u8; 1000];
        super::ex_cmds_retired::dialog_msg(storage.as_mut_ptr(), prompt_text(kind), name);
        confirm_dialog(storage.as_mut_ptr()) == id(1)
    }
}
/// Checks that `buffer` is not read-only, asking the user when that is on. Returns the "force" flag
/// to write with, or `None` when the write is refused; the user knows why.
fn check_readonly(force: bool, buffer: LiveBuffer<'_>) -> Option<bool> {
    if force {
        return Some(true);
    }
    let readonly = buffer.read(buf::READONLY) != 0;
    let full_name = buffer.read(buf::FULL_NAME);
    // SAFETY: The name of a live buffer is null or NUL-terminated.
    let protected = readonly
        || unsafe {
            crate::filesystem::os_path_exists(full_name)
                && crate::filesystem::reovim_os_file_is_writable(full_name) == 0
        };
    if !protected {
        return Some(false);
    }
    let name = buffer.read(buf::FNAME);
    if confirmed() && !name.is_null() {
        return prompt(if readonly { 2 } else { 3 }, name).then_some(true);
    }
    if readonly {
        write_ctrl_error(0, ptr::null(), 0);
    } else {
        write_ctrl_error(1, name, 0);
    }
    None
}
/// Checks that writing `buffer` as `name` overwrites nothing by accident, asking the user when that
/// is on. Returns the "force" flag to write with, or `None` when the write is refused.
///
/// # Safety
/// `buffer` is a live buffer; `name` and `full` are NUL-terminated paths.
pub(crate) unsafe fn check_overwrite(
    mut force: bool,
    append: bool,
    buffer: *mut c_void,
    name: *mut u8,
    full: *mut u8,
    other: bool,
) -> Option<bool> {
    // SAFETY: The caller's paths and buffer are live; the swap name is owned and freed on every path.
    unsafe {
        let flags = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .read(reovim_state::typed_refs::buf::FLAGS);
        if (other
            || (!crate::value::window::bt_nofilename(buffer)
                && (flags & id(2) != 0
                    || (flags & id(3) != 0
                        && !reovim_base::option_values::CPOPTIONS
                            .read()
                            .to_bytes()
                            .contains(&(id(4) as u8)))
                    || flags & id(5) != 0)))
            && !reovim_base::option_values::WRITEANY.get()
            && crate::filesystem::os_path_exists(full)
        {
            if !force && !append {
                if cfg!(unix) && crate::filesystem::os_isdir(full) {
                    write_ctrl_error(2, full, 0);
                    return None;
                }
                if confirmed() {
                    if !prompt(0, name) {
                        return None;
                    }
                    force = true;
                } else {
                    write_ctrl_error(3, ptr::null(), 0);
                    return None;
                }
            }
            if other && reovim_base::editor_globals::emsg_silent() == 0 {
                let mut dir_buf = if reovim_base::option_values::DIRECTORY.first_byte() == 0 {
                    vec![b'.', 0]
                } else {
                    let mut dir = vec![0u8; native::PATH_SIZE];
                    let directory = reovim_base::option_values::DIRECTORY.read();
                    let mut source = directory.as_ptr().cast_mut().cast::<u8>();
                    crate::options::copy_option_part(
                        &mut source,
                        dir.as_mut_ptr(),
                        native::PATH_SIZE,
                        c",".as_ptr().cast_mut().cast(),
                    );
                    dir
                };
                let swap = super::ex_cmds_retired::makeswapname(
                    name,
                    full,
                    super::ranges::cur_buffer(),
                    dir_buf.as_mut_ptr(),
                );
                if crate::filesystem::os_path_exists(swap) {
                    if confirmed() {
                        if !prompt(1, swap) {
                            reovim_xfree(swap.cast());
                            return None;
                        }
                        force = true;
                    } else {
                        write_ctrl_error(4, swap, 0);
                        reovim_xfree(swap.cast());
                        return None;
                    }
                }
                reovim_xfree(swap.cast());
            }
        }
        Some(force)
    }
}
/// [`check_readonly`] for a command, whose "!" the user may add when asked.
fn allow_readonly(e: &mut ExCommand<'_>, buffer: LiveBuffer<'_>) -> bool {
    let force = check_readonly(e.forceit != 0, buffer);
    if force == Some(true) {
        e.set_forceit(1);
    }
    force.is_some()
}

/// [`check_overwrite`] for a command, whose "!" the user may add when asked.
///
/// # Safety
/// As for [`check_overwrite`].
unsafe fn allow_overwrite(
    e: &mut ExCommand<'_>,
    buffer: *mut c_void,
    name: *mut u8,
    full: *mut u8,
    other: bool,
) -> bool {
    // SAFETY: The caller contract is the same.
    let force =
        unsafe { check_overwrite(e.forceit != 0, e.append != 0, buffer, name, full, other) };
    if force == Some(true) {
        e.set_forceit(1);
    }
    force.is_some()
}

/// Writes the current buffer, or its lines in the command's range, to the file named in the
/// argument or to its own. Autocommands may switch buffers or names in between.
pub(crate) fn reovim_do_write(e: &mut ExCommand<'_>) -> i32 {
    // SAFETY: The argument is NUL-terminated, and the current buffer and its names are live at
    // every step: they are read again after each callback.
    unsafe {
        let mut name = ptr::null_mut();
        let mut full = e.arg;
        let mut allocated = ptr::null_mut();
        let mut alternate = ptr::null_mut();
        let mut result = 0;
        if reovim_write_disabled() {
            return 0;
        }
        'write: {
            let other = if *full == 0 {
                if e.cmdidx == id(6) {
                    write_ctrl_error(5, ptr::null(), 0);
                    break 'write;
                }
                false
            } else {
                name = full;
                allocated = super::ex_cmds_retired::fix_fname(full);
                if !allocated.is_null() {
                    full = allocated;
                }
                crate::storage::buffer_retired::otherfile(full)
            };
            if other {
                alternate = if reovim_base::option_values::CPOPTIONS
                    .read()
                    .to_bytes()
                    .contains(&(id(7) as u8))
                    || e.cmdidx == id(6)
                {
                    super::ex_cmds_retired::setaltfname(full, name, 1)
                } else {
                    super::ex_cmds_retired::buflist_findname(full)
                };
                if !alternate.is_null()
                    && !reovim_state::typed_refs::BufferRef::from_raw_unchecked(alternate)
                        .read(reovim_state::typed_refs::buf::MEMFILE)
                        .is_null()
                {
                    write_ctrl_error(6, ptr::null(), 0);
                    break 'write;
                }
            }
            if !other
                && (super::ex_cmds_retired::bt_dontwrite_msg(super::ranges::cur_buffer())
                    || reovim_cmd_check_filename() == 0
                    || (cfg!(unix)
                        && reovim_write_writable(
                            crate::command::ranges::live_buffer()
                                .read(reovim_state::typed_refs::buf::FULL_NAME)
                                .cast_const(),
                        ) == 0)
                    || !allow_readonly(e, crate::command::ranges::live_buffer()))
            {
                break 'write;
            }
            if !other {
                let cur_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    super::ranges::cur_buffer(),
                );
                full = cur_ref.read(reovim_state::typed_refs::buf::FULL_NAME);
                name = cur_ref.read(reovim_state::typed_refs::buf::FNAME);
                if (e.line1 != 1 || e.line2 != lines())
                    && e.forceit == 0
                    && e.append == 0
                    && !reovim_base::option_values::WRITEANY.get()
                {
                    if confirmed() {
                        if confirm_dialog(prompt_text(4)) != id(1) {
                            break 'write;
                        }
                        e.set_forceit(1);
                    } else {
                        write_ctrl_error(7, ptr::null(), 0);
                        break 'write;
                    }
                }
            }
            if allow_overwrite(e, super::ranges::cur_buffer(), name, full, other) {
                if e.cmdidx == id(6) && !alternate.is_null() {
                    let original = super::ranges::cur_buffer();
                    crate::autocmd::apply_autocmds(
                        id(8),
                        ptr::null(),
                        ptr::null(),
                        false,
                        super::ranges::cur_buffer(),
                    );
                    crate::autocmd::apply_autocmds(
                        id(8),
                        ptr::null(),
                        ptr::null(),
                        false,
                        alternate,
                    );
                    if super::ranges::cur_buffer() != original || crate::ex_eval::aborting() {
                        break 'write;
                    }
                    let alt_ref =
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(alternate);
                    let cur_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        super::ranges::cur_buffer(),
                    );
                    for field in [
                        reovim_state::typed_refs::buf::FNAME,
                        reovim_state::typed_refs::buf::FULL_NAME,
                        reovim_state::typed_refs::buf::SFNAME,
                    ] {
                        name = alt_ref.read(field);
                        alt_ref.write(field, cur_ref.read(field));
                        cur_ref.write(field, name);
                    }
                    super::ex_cmds_retired::buf_name_changed(super::ranges::cur_buffer());
                    crate::autocmd::apply_autocmds(
                        id(9),
                        ptr::null(),
                        ptr::null(),
                        false,
                        super::ranges::cur_buffer(),
                    );
                    crate::autocmd::apply_autocmds(
                        id(9),
                        ptr::null(),
                        ptr::null(),
                        false,
                        alternate,
                    );
                    let alt_ref =
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(alternate);
                    if alt_ref.read(reovim_state::typed_refs::buf::LISTED) == 0 {
                        alt_ref.write(reovim_state::typed_refs::buf::LISTED, 1);
                        crate::autocmd::apply_autocmds(
                            id(10),
                            ptr::null(),
                            ptr::null(),
                            false,
                            alternate,
                        );
                    }
                    if super::ranges::cur_buffer() != original || crate::ex_eval::aborting() {
                        break 'write;
                    }
                    let cur_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        super::ranges::cur_buffer(),
                    );
                    if *cur_ref.read(reovim_state::typed_refs::buf::FILETYPE) == 0 {
                        if super::ex_cmds_retired::augroup_exists(c"filetypedetect".as_ptr().cast())
                        {
                            super::ex_cmds_retired::do_doautocmd(
                                c"filetypedetect BufRead".as_ptr().cast_mut().cast(),
                                true,
                                ptr::null_mut(),
                            );
                        }
                        crate::value::window::frame::direct::do_modelines(0);
                    }
                    name = crate::command::ranges::live_buffer()
                        .read(reovim_state::typed_refs::buf::SFNAME);
                }
                if !make_parent_dir(e, name) {
                    break 'write;
                }
                let missing = crate::command::ranges::live_buffer()
                    .read(reovim_state::typed_refs::buf::FULL_NAME)
                    .is_null();
                result = super::ex_cmds_retired::buf_write(
                    super::ranges::cur_buffer(),
                    full,
                    name,
                    e.line1,
                    e.line2,
                    e.as_mut_ptr().cast(),
                    e.append != 0,
                    e.forceit != 0,
                    true,
                    false,
                );
                if e.cmdidx == id(6) && result == 1 {
                    reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        super::ranges::cur_buffer(),
                    )
                    .write(reovim_state::typed_refs::buf::READONLY, 0);
                    reovim_base::editor_globals::set_redraw_tabline(true);
                }
                if e.cmdidx == id(6) || missing {
                    crate::value::window::frame::direct::do_autochdir();
                }
            }
        }
        reovim_xfree(allocated.cast());
        result
    }
}
/// # Safety
/// Buffer references are validated after writes/autocommands; iteration restarts exactly as Native when a buffer was deleted.
pub(crate) fn reovim_do_wqall(e: &mut ExCommand<'_>) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:wqall`/`:wall`.
    unsafe {
        let mut errors = 0;
        let force = e.forceit;
        let exiting = reovim_base::editor_globals::exiting();
        if matches_command(e.cmdidx, &[11, 12]) {
            if !reovim_cmd_before_quit_all(force != 0) {
                return;
            }
            reovim_base::editor_globals::set_exiting(true);
        }
        let mut buffer = *super::ranges::first_buffer();
        while !buffer.is_null() {
            let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer);
            if reovim_base::editor_globals::exiting()
                && e.forceit == 0
                && !buf_ref
                    .read(reovim_state::typed_refs::buf::TERMINAL)
                    .is_null()
                && crate::value::window::host::job_running(
                    buf_ref.read(reovim_state::typed_refs::buf::CHANNEL) as u64,
                )
            {
                super::ex_cmds_retired::no_write_message_buf(buffer);
                errors += 1;
                buffer = buf_ref.read(reovim_state::typed_refs::buf::NEXT);
                continue;
            } else if !super::ex_cmds_retired::bufIsChanged(buffer)
                || super::ex_cmds_retired::bt_dontwrite(buffer)
            {
                buffer = buf_ref.read(reovim_state::typed_refs::buf::NEXT);
                continue;
            }
            if reovim_write_disabled() {
                errors += 1;
                break;
            }
            let Some(live) = LiveBuffer::from_raw(buffer) else {
                break;
            };
            let full_name = buf_ref.read(reovim_state::typed_refs::buf::FULL_NAME);
            let fname = buf_ref.read(reovim_state::typed_refs::buf::FNAME);
            if full_name.is_null() {
                write_ctrl_error(
                    8,
                    ptr::null(),
                    i64::from(buf_ref.read(reovim_state::typed_refs::buf::NUMBER)),
                );
                errors += 1;
            } else if !allow_readonly(e, live)
                || !allow_overwrite(e, buffer, fname, full_name, false)
            {
                errors += 1;
            } else {
                let mut reference = BufferReference::default();
                super::ex_cmds_retired::set_bufref((&raw mut reference).cast(), buffer);
                if !make_parent_dir(e, fname) || reovim_cmd_write_all(buffer, e.forceit != 0) == 0 {
                    errors += 1;
                }
                if !super::ex_cmds_retired::bufref_valid((&raw mut reference).cast()) {
                    buffer = *super::ranges::first_buffer();
                }
            }
            e.set_forceit(force);
            buffer = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::NEXT);
        }
        if reovim_base::editor_globals::exiting() {
            if errors == 0 {
                crate::event::lifecycle::leave::getout(0);
            }
            reovim_not_exiting(exiting);
        }
    }
}
fn matches_command(command: i32, indices: &[usize]) -> bool {
    indices.iter().any(|i| command == id(*i))
}
