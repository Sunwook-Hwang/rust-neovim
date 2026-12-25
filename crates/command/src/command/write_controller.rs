//! Full write/saveas, overwrite, readonly and write-all controllers.
use super::{
    buffer_commands::{reovim_cmd_check_filename, reovim_cmd_write_all},
    display::reovim_not_exiting,
    ex_cmds_retired::write_controller_native as native,
    lifecycle::reovim_cmd_before_quit_all,
    ranges::lines,
    write_commands::{make_parent_dir, reovim_write_disabled, reovim_write_writable},
};
use crate::allocation::reovim_xfree;
use crate::value::window::WriteName;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::text::option_parts;
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::{LiveBuffer, buf};
use std::borrow::Cow;
fn write_ctrl_error(kind: i32, text: crate::message::FormatArg<'_>, number: i64) {
    match kind {
        0 => {
            crate::message::emsg_cstr(c"E45: 'readonly' option is set (add ! to override)");
        }
        1 => {
            crate::message::semsg_fmt(c"E505: \"%s\" is read-only (add ! to override)", &[text]);
        }
        2 => {
            crate::message::semsg_fmt(c"E17: \"%s\" is a directory", &[text]);
        }
        3 => {
            crate::message::emsg_cstr(c"E13: File exists (add ! to override)");
        }
        4 => {
            crate::message::semsg_fmt(c"E768: Swap file exists: %s (:silent! overrides)", &[text]);
        }
        5 => {
            crate::message::emsg_cstr(c"E471: Argument required");
        }
        6 => {
            crate::message::emsg_cstr(c"E139: File is loaded in another buffer");
        }
        7 => {
            crate::message::emsg_cstr(c"E140: Use ! to write partial buffer");
        }
        _ => {
            crate::message::semsg_fmt(
                c"E141: No file name for buffer %lld",
                &[crate::message::FormatArg::Unsigned(number as u64)],
            );
        }
    }
}
fn prompt_text(kind: i32) -> &'static core::ffi::CStr {
    match kind {
        0 => c"Overwrite existing file \"%s\"?",
        1 => c"Swap file \"%s\" exists, overwrite anyway?",
        2 => c"'readonly' option is set for \"%s\".\nDo you wish to write anyway?",
        3 => c"File permissions of \"%s\" are read-only.\nIt may still be possible to write it.\nDo you wish to try?",
        _ => c"Write partial file?",
    }
}
fn confirm_dialog(text: &core::ffi::CStr) -> i32 {
    crate::message::vim_dialog_bytes(text.to_bytes(), 2, crate::message::YesNoDialog::Binary)
}
use native::id;
fn confirmed() -> bool {
    reovim_base::option_values::CONFIRM.get()
        || super::buffer_commands::modifier_flags() & id(0) != 0
}
fn format_prompt(kind: i32, name: Option<&CStr>) -> [u8; 1000] {
    let mut storage = [0u8; 1000];
    super::services::format_single_string_into(
        &mut storage,
        prompt_text(kind).to_bytes(),
        Some(name.unwrap_or(c"Untitled").to_bytes()),
    );
    storage
}
fn confirm_prompt(storage: &[u8; 1000]) -> bool {
    CStr::from_bytes_until_nul(storage).is_ok_and(|text| confirm_dialog(text) == id(1))
}
/// Checks that `buffer` is not read-only, asking the user when that is on. Returns the "force" flag
/// to write with, or `None` when the write is refused; the user knows why.
fn check_readonly(force: bool, buffer: LiveBuffer<'_>) -> Option<bool> {
    if force {
        return Some(true);
    }
    let readonly = buffer.read(buf::READONLY) != 0;
    let protected = readonly
        || buffer.read_cstr(buf::FULL_NAME).is_some_and(|name| {
            crate::filesystem::os_path_exists(name) && !crate::filesystem::file_is_writable(name)
        });
    if !protected {
        return Some(false);
    }
    let name = buffer.read_cstr(buf::FNAME);
    if confirmed() && name.is_some() {
        let storage = format_prompt(if readonly { 2 } else { 3 }, name);
        return confirm_prompt(&storage).then_some(true);
    }
    if readonly {
        write_ctrl_error(0, crate::message::FormatArg::Null, 0);
    } else {
        write_ctrl_error(1, name.into(), 0);
    }
    None
}
/// Checks that writing `buffer` as `name` overwrites nothing by accident, asking the user when that
/// is on. Returns the "force" flag to write with, or `None` when the write is refused.
fn check_overwrite_live(
    mut force: bool,
    append: bool,
    buffer: LiveBuffer<'_>,
    name: Option<&CStr>,
    full: &CStr,
    other: bool,
) -> Option<bool> {
    let flags = buffer.read(buf::FLAGS);
    let name_ptr = name.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    // SAFETY: `buffer` is live, `name`/`full` are null or NUL-terminated paths, and any swap name is freed once.
    unsafe {
        if (other
            || (!crate::value::window::bt_nofilename(buffer.as_ptr())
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
                    write_ctrl_error(2, crate::message::FormatArg::Str(full), 0);
                    return None;
                }
                if confirmed() {
                    let storage = format_prompt(0, name);
                    if !confirm_prompt(&storage) {
                        return None;
                    }
                    force = true;
                } else {
                    write_ctrl_error(3, crate::message::FormatArg::Null, 0);
                    return None;
                }
            }
            if other && reovim_base::editor_globals::emsg_silent() == 0 {
                let directory = reovim_base::option_values::DIRECTORY.read();
                let mut dir_buf = option_parts(directory.to_bytes())
                    .at_most(native::PATH_SIZE - 1)
                    .next()
                    .map_or_else(|| vec![b'.'], Cow::into_owned);
                drop(directory);
                dir_buf.push(0);
                let swap = super::ex_cmds_retired::makeswapname(
                    name_ptr,
                    full.as_ptr().cast_mut().cast(),
                    super::ranges::cur_buffer(),
                    dir_buf.as_mut_ptr(),
                );
                if !swap.is_null() {
                    let swap_cstr = CStr::from_ptr(swap.cast());
                    if crate::filesystem::os_path_exists(swap_cstr) {
                        if confirmed() {
                            let storage = format_prompt(1, Some(swap_cstr));
                            if !confirm_prompt(&storage) {
                                reovim_xfree(swap.cast());
                                return None;
                            }
                            force = true;
                        } else {
                            write_ctrl_error(4, crate::message::FormatArg::Str(swap_cstr), 0);
                            reovim_xfree(swap.cast());
                            return None;
                        }
                    }
                }
                reovim_xfree(swap.cast());
            }
        }
    }
    Some(force)
}

/// Checks that writing `buffer` to its own file overwrites nothing by accident, asking the user when
/// that is on. Returns the "force" flag to write with, or `None` when the write is refused or the
/// buffer was wiped out while the question was open.
pub(crate) fn check_own_overwrite(force: bool, buffer: BufferNumber) -> Option<bool> {
    let live = buffer.get()?;
    let copy = |field| live.read_cstr(field).map(CStr::to_owned);
    let (name, full) = (copy(buf::FNAME), copy(buf::FULL_NAME)?);
    let granted = check_overwrite_live(force, false, live, name.as_deref(), &full, false)?;
    buffer.is_live().then_some(granted)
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
fn allow_overwrite(
    e: &mut ExCommand<'_>,
    buffer: LiveBuffer<'_>,
    name: Option<&CStr>,
    full: &CStr,
    other: bool,
) -> bool {
    let force = check_overwrite_live(e.forceit != 0, e.append != 0, buffer, name, full, other);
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
        // The names that are written to, unless they are the buffer's own. They are copies: the
        // questions to the user and the autocommands can change or remove the names of the buffer.
        let mut argument = None;
        let mut alternate = BufferNumber::NONE;
        // The buffer whose own names are used: the questions to the user can wipe it out.
        let mut named = BufferNumber::NONE;
        let mut result = 0;
        if reovim_write_disabled() {
            return 0;
        }
        'write: {
            let other = if e.arg().is_empty() {
                if e.cmdidx == id(6) {
                    write_ctrl_error(5, crate::message::FormatArg::Null, 0);
                    break 'write;
                }
                false
            } else {
                let name = e.arg_cstr().to_owned();
                let expanded = super::ex_cmds_retired::fix_fname(e.arg);
                let full = if expanded.is_null() {
                    name.clone()
                } else {
                    CStr::from_ptr(expanded.cast()).to_owned()
                };
                reovim_xfree(expanded.cast());
                let other =
                    crate::storage::buffer_retired::otherfile(full.as_ptr().cast_mut().cast());
                argument = Some((full, name));
                other
            };
            if other && let Some((full, name)) = &argument {
                let full = full.as_ptr().cast_mut().cast();
                let other_buffer = if reovim_base::option_values::CPOPTIONS
                    .read()
                    .to_bytes()
                    .contains(&(id(7) as u8))
                    || e.cmdidx == id(6)
                {
                    super::ex_cmds_retired::setaltfname(full, name.as_ptr().cast_mut().cast(), 1)
                } else {
                    super::ex_cmds_retired::buflist_findname(full)
                };
                alternate = BufferNumber::of_opt(LiveBuffer::from_raw(other_buffer));
                if alternate
                    .get()
                    .is_some_and(|buffer| !buffer.read(buf::MEMFILE).is_null())
                {
                    write_ctrl_error(6, crate::message::FormatArg::Null, 0);
                    break 'write;
                }
            }
            if !other
                && (super::ex_cmds_retired::bt_dontwrite_msg(super::ranges::cur_buffer())
                    || reovim_cmd_check_filename() == 0
                    || (cfg!(unix)
                        && crate::command::ranges::live_buffer()
                            .read_cstr(buf::FULL_NAME)
                            .is_some_and(|name| !reovim_write_writable(name)))
                    || !allow_readonly(e, crate::command::ranges::live_buffer()))
            {
                break 'write;
            }
            let (full, mut name) = if other && let Some((full, name)) = argument {
                (full, Some(name))
            } else {
                let current = crate::command::ranges::live_buffer();
                named = BufferNumber::of(current);
                let copy = |field| current.read_cstr(field).map(CStr::to_owned);
                let (Some(full), Some(name)) = (copy(buf::FULL_NAME), copy(buf::FNAME)) else {
                    // The question about 'readonly' was open and the current buffer is another one
                    // now, without a name.
                    break 'write;
                };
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
                        write_ctrl_error(7, crate::message::FormatArg::Null, 0);
                        break 'write;
                    }
                }
                (full, Some(name))
            };
            if allow_overwrite(
                e,
                crate::command::ranges::live_buffer(),
                name.as_deref(),
                &full,
                other,
            ) {
                if !other && !named.is_live() {
                    crate::message::emsg_cstr(
                        c"E203: Autocommands deleted or unloaded buffer to be written",
                    );
                    break 'write;
                }
                let mut names_changed = false;
                if e.cmdidx == id(6) && alternate.is_live() {
                    let original = super::ranges::cur_buffer();
                    crate::autocmd::apply_autocmds(
                        id(8),
                        ptr::null(),
                        ptr::null(),
                        false,
                        super::ranges::cur_buffer(),
                    );
                    if let Some(other_buffer) = alternate.get() {
                        crate::autocmd::apply_autocmds(
                            id(8),
                            ptr::null(),
                            ptr::null(),
                            false,
                            other_buffer.as_ptr(),
                        );
                    }
                    if super::ranges::cur_buffer() != original || crate::ex_eval::aborting() {
                        break 'write;
                    }
                    if let Some(alt_ref) = alternate.get().map(LiveBuffer::raw) {
                        let cur_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                            super::ranges::cur_buffer(),
                        );
                        for field in [
                            reovim_state::typed_refs::buf::FNAME,
                            reovim_state::typed_refs::buf::FULL_NAME,
                            reovim_state::typed_refs::buf::SFNAME,
                        ] {
                            let theirs = alt_ref.read(field);
                            alt_ref.write(field, cur_ref.read(field));
                            cur_ref.write(field, theirs);
                        }
                        super::ex_cmds_retired::buf_name_changed(super::ranges::cur_buffer());
                    } else if crate::value::window::frame::direct::setfname(
                        // The buffer that held the new name is gone: there is none to exchange with.
                        // As in nvim only the full name is left.
                        super::ranges::cur_buffer(),
                        full.as_ptr().cast_mut().cast(),
                        ptr::null_mut(),
                        true,
                    ) == 0
                    {
                        break 'write;
                    }
                    crate::autocmd::apply_autocmds(
                        id(9),
                        ptr::null(),
                        ptr::null(),
                        false,
                        super::ranges::cur_buffer(),
                    );
                    if let Some(alt) = alternate.get() {
                        crate::autocmd::apply_autocmds(
                            id(9),
                            ptr::null(),
                            ptr::null(),
                            false,
                            alt.as_ptr(),
                        );
                    }
                    // Without the buffer with the old name there is only the file left to write.
                    if let Some(alt_ref) = alternate.get().map(LiveBuffer::raw)
                        && alt_ref.read(reovim_state::typed_refs::buf::LISTED) == 0
                    {
                        alt_ref.write(reovim_state::typed_refs::buf::LISTED, 1);
                        crate::autocmd::apply_autocmds(
                            id(10),
                            ptr::null(),
                            ptr::null(),
                            false,
                            alt_ref.as_ptr(),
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
                    // The autocommands may have changed the names, or have removed them.
                    name = crate::command::ranges::live_buffer()
                        .read_cstr(buf::SFNAME)
                        .map(CStr::to_owned);
                    names_changed = true;
                }
                if !make_parent_dir(e, name.as_deref().unwrap_or(&full)) {
                    break 'write;
                }
                let current = crate::command::ranges::live_buffer();
                let (full, name) = if names_changed {
                    let short = name.is_some().then_some(WriteName::BufferShort);
                    (WriteName::File(&full), short)
                } else if named.names(Some(current)) {
                    (WriteName::BufferFull, Some(WriteName::shown(current)))
                } else {
                    (WriteName::File(&full), name.as_deref().map(WriteName::File))
                };
                let missing = crate::command::ranges::live_buffer()
                    .read(reovim_state::typed_refs::buf::FULL_NAME)
                    .is_null();
                result = super::ex_cmds_retired::buf_write(
                    crate::command::ranges::live_buffer_mut(),
                    full,
                    name,
                    e.line1,
                    e.line2,
                    Some(&**e),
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
            let held = BufferNumber::of(live);
            let copy = |field| live.read_cstr(field).map(CStr::to_owned);
            let (full_name, fname) = (copy(buf::FULL_NAME), copy(buf::FNAME));
            if full_name.is_none() {
                write_ctrl_error(8, crate::message::FormatArg::Null, i64::from(live.number()));
            }
            // The questions to the user can wipe the buffer out.
            let written = full_name.is_some_and(|full_name| {
                allow_readonly(e, live)
                    && held.get().is_some_and(|live| {
                        allow_overwrite(e, live, fname.as_deref(), &full_name, false)
                    })
                    && make_parent_dir(e, fname.as_deref().unwrap_or(&full_name))
                    && held.is_live()
                    && reovim_cmd_write_all(buffer, e.forceit != 0) != 0
            });
            if !written {
                errors += 1;
            }
            if !held.is_live() {
                buffer = *super::ranges::first_buffer();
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
