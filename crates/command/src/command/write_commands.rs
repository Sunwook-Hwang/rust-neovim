//! File naming, write dispatch and buffer transition policy live in Rust.
use super::{
    buffer_commands::{reovim_cmd_autowrite, reovim_cmd_dialog_changed},
    ranges::{Exarg, lines},
};
use crate::allocation::reovim_xfree;
use core::{ffi::CStr, ptr};
use reovim_state::typed_refs::{
    LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, buf, win,
};

enum WriteError<'a> {
    SecureMode,
    Sandbox,
    NotWritable(&'a [u8]),
    WriteDisabled,
    BufferDeleted(&'a [u8]),
    InvalidArgument,
}

fn format_write_error_slice(dst: &mut [u8], prefix: &[u8], arg: &[u8], suffix: &[u8]) -> usize {
    super::shell_controller::bounded_write_slice(dst, &[prefix, arg, suffix])
}

fn write_error(err: WriteError<'_>) {
    use crate::message::emsg_cstr;
    let (prefix, arg, suffix) = match err {
        WriteError::SecureMode => {
            emsg_cstr(c"E12: Command not allowed in secure mode in current dir or tag search");
            return;
        }
        WriteError::Sandbox => {
            emsg_cstr(c"E48: Not allowed in sandbox");
            return;
        }
        WriteError::NotWritable(name) => (
            b"E503: \"".as_slice(),
            name,
            b"\" is not a file or writable device".as_slice(),
        ),
        WriteError::WriteDisabled => {
            emsg_cstr(c"E142: File not written: Writing is disabled by 'write' option");
            return;
        }
        WriteError::BufferDeleted(name) => (
            b"E143: Autocommands unexpectedly deleted new buffer ".as_slice(),
            name,
            b"".as_slice(),
        ),
        WriteError::InvalidArgument => {
            emsg_cstr(c"E474: Invalid argument");
            return;
        }
    };
    let mut buf = [0u8; 1025];
    format_write_error_slice(&mut buf, prefix, arg, suffix);
    if let Ok(cstr) = CStr::from_bytes_until_nul(&buf) {
        emsg_cstr(cstr);
    }
}

fn id(i: usize) -> i32 {
    super::ex_cmds_retired::reovim_write_ids[i]
}

#[inline(always)]
fn curbuf_live<'a>() -> LiveBuffer<'a> {
    crate::value::window::host::curbuf_live().expect("curbuf is non-null")
}

#[inline(always)]
fn curbuf_live_mut<'a>() -> LiveBufferMut<'a> {
    crate::value::window::host::curbuf_live_mut().expect("curbuf is non-null")
}

#[inline(always)]
fn curwin_live<'a>() -> LiveWindow<'a> {
    crate::value::window::host::curwin_live().expect("curwin is non-null")
}

#[inline(always)]
fn curwin_live_mut<'a>() -> LiveWindowMut<'a> {
    crate::value::window::host::curwin_live_mut().expect("curwin is non-null")
}

#[inline(always)]
fn set_current_cursor_line(line: i32) {
    let mut pos = curwin_live().read(win::CURSOR);
    pos.line = line;
    curwin_live_mut().write(win::CURSOR, pos);
}

fn wnext_target_index(cmd: &[u8], arg_index: i32, line2: i32) -> i32 {
    if cmd.get(1) == Some(&b'n') {
        arg_index.wrapping_add(line2)
    } else {
        arg_index.wrapping_sub(line2)
    }
}

fn is_invalid_ex_file_args(has_arg: bool, addr_count: i32, line2: i32) -> bool {
    addr_count > 0 && (has_arg || line2 > 0 || addr_count > 1)
}

fn getfile_ecmd_flags(hide: bool, force: bool) -> i32 {
    let mut flags = 0;
    if hide {
        flags += id(12);
    }
    if force {
        flags += id(13);
    }
    flags
}

/// # Safety
/// Host globals and callbacks must retain Native lifetimes across error reporting.
pub extern "C-unwind" fn reovim_write_secure() -> bool {
    // SAFETY: Main-thread secure/sandbox globals are initialized.
    let err = unsafe {
        let sec = super::ex_cmds_retired::write_native::secure();
        if *sec != 0 {
            *sec = 2;
            Some(WriteError::SecureMode)
        } else if *super::ex_cmds_retired::write_native::sandbox() != 0 {
            Some(WriteError::Sandbox)
        } else {
            None
        }
    };
    if let Some(err) = err {
        write_error(err);
        return true;
    }
    false
}

/// # Safety
/// Name is a terminated Native path, borrowed by the filesystem and message services.
pub(crate) unsafe extern "C-unwind" fn reovim_write_writable(name: *const u8) -> i32 {
    // SAFETY: Caller supplies a valid NUL-terminated path pointer.
    let (not_writable, name_bytes) = unsafe {
        let nodetype = crate::filesystem::executable::reovim_os_nodetype(name);
        let bytes = if name.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(name.cast()).to_bytes()
        };
        (nodetype == id(0), bytes)
    };
    if not_writable {
        write_error(WriteError::NotWritable(name_bytes));
        0
    } else {
        1
    }
}

/// # Safety
/// Host refers to live writing options and error services.
pub(crate) fn reovim_write_disabled() -> bool {
    // SAFETY: Main-thread write-option global is initialized.
    let enabled = unsafe { *super::buffer_commands::write() != 0 };
    if enabled {
        return false;
    }
    write_error(WriteError::WriteDisabled);
    true
}

/// # Safety
/// Name is owned by the Native allocator and consumed exactly once.
pub(crate) unsafe extern "C-unwind" fn reovim_write_deleted(name: *mut u8) {
    // SAFETY: Caller transfers ownership of `name` (or null) on the editor main thread.
    unsafe {
        let name_bytes = if name.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(name.cast()).to_bytes()
        };
        write_error(WriteError::BufferDeleted(name_bytes));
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
    let cur = curbuf_live();
    let full_name = cur.read(buf::FULL_NAME);
    let changed = crate::value::window::host::is_buffer_changed(cur);
    // SAFETY: `e` is a valid main-thread `Exarg` pointer and `cur`/`full_name` are live for `:update`.
    unsafe {
        if changed
            || (!crate::value::window::bt_nofilename(cur.as_ptr())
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
        let usefilter = {
            let ex = &mut *e;
            if ex.cmdidx == id(1) {
                ex.line1 = 1;
                ex.line2 = lines();
            }
            ex.usefilter != 0
        };
        if usefilter {
            super::shell_controller::reovim_do_bang(1, e, false, true, false);
        } else {
            super::write_controller::reovim_do_write(e);
        }
    }
}

/// # Safety
/// Command has a second character, as required by the Native command table.
pub(crate) fn reovim_ex_wnext(e: *mut Exarg) {
    let index = curwin_live().read(win::ARG_INDEX);
    let line_count = lines();
    // SAFETY: `e` is a valid main-thread `Exarg` pointer with NUL-terminated `cmd` for `:wnext`/`:wprevious`.
    unsafe {
        let next = {
            let ex = &mut *e;
            let cmd_bytes = if ex.cmd.is_null() {
                &[][..]
            } else {
                CStr::from_ptr(ex.cmd.cast()).to_bytes()
            };
            let next = wnext_target_index(cmd_bytes, index, ex.line2);
            ex.line1 = 1;
            ex.line2 = line_count;
            next
        };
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
        let original = curbuf_live().as_ptr();
        crate::autocmd::apply_autocmds(id(2), ptr::null(), ptr::null(), false, original);
        if original != curbuf_live().as_ptr() || crate::ex_eval::aborting() {
            return 0;
        }
        let (full, short, display, has_display) = {
            let mut cur = curbuf_live_mut();
            let full = cur.read(buf::FULL_NAME);
            let short = cur.read(buf::SFNAME);
            let display = cur.read(buf::FNAME);
            let has_display = !cur.read_cstr_bytes(buf::FNAME).is_empty();
            cur.write(buf::FULL_NAME, ptr::null_mut());
            cur.write(buf::SFNAME, ptr::null_mut());
            (full, short, display, has_display)
        };
        if crate::value::window::frame::direct::setfname(
            curbuf_live().as_ptr(),
            name,
            ptr::null_mut(),
            true,
        ) == 0
        {
            let mut cur = curbuf_live_mut();
            cur.write(buf::FULL_NAME, full);
            cur.write(buf::SFNAME, short);
            return 0;
        }
        {
            let mut cur = curbuf_live_mut();
            let flags = cur.read(buf::FLAGS);
            cur.write(buf::FLAGS, flags | id(4));
        }
        if has_display {
            let old = crate::value::window::frame::direct::buflist_new(
                full,
                display,
                curwin_live().read(win::CURSOR).line,
                0,
            );
            if let Some(old_buf) = LiveBuffer::from_raw(old)
                && *super::buffer_commands::modifier_flags() & id(5) == 0
            {
                let alt_num = old_buf.number();
                curwin_live_mut().write(win::ALT_FNUM, alt_num);
            }
        }
        reovim_xfree(full.cast());
        reovim_xfree(short.cast());
        crate::autocmd::apply_autocmds(
            id(3),
            ptr::null(),
            ptr::null(),
            false,
            curbuf_live().as_ptr(),
        );
        crate::value::window::frame::direct::do_autochdir();
        1
    }
}

/// # Safety
/// Exarg strings and live current buffer fields retain Native command lifetimes.
pub(crate) fn reovim_ex_file(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer with null or NUL-terminated `arg` for `:file`.
    unsafe {
        let (arg_ptr, addr_count, line2, forceit, empty_arg) = {
            let ex = &*e;
            let arg_bytes = if ex.arg.is_null() {
                &[][..]
            } else {
                CStr::from_ptr(ex.arg.cast()).to_bytes()
            };
            (
                ex.arg,
                ex.addr_count,
                ex.line2,
                ex.forceit != 0,
                arg_bytes.is_empty(),
            )
        };
        if is_invalid_ex_file_args(!empty_arg, addr_count, line2) {
            write_error(WriteError::InvalidArgument);
            return;
        }
        if !empty_arg || addr_count == 1 {
            if reovim_write_rename(arg_ptr) == 0 {
                return;
            }
            reovim_base::editor_globals::set_redraw_tabline(true);
        }
        if empty_arg || !super::ex_cmds_retired::shortmess(id(6)) {
            super::ex_cmds_retired::fileinfo(0, 0, forceit);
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
    // SAFETY: main-thread lock predicates for `:edit`/getfile.
    if !crate::value::window::reovim_check_can_set_curbuf_forceit(i32::from(force))
        || unsafe { crate::value::window::host::text_locked() }
        || reovim_features::upcall_exports::reovim_upcall_feat_cmp_curbuf_locked()
    {
        return id(7);
    }
    // SAFETY: `full`/`short` are null or NUL-terminated paths and `curbuf`/`curwin` are live.
    unsafe {
        let mut owned = ptr::null_mut();
        let other = if number == 0 {
            super::ex_cmds_retired::fname_expand(
                curbuf_live().as_ptr(),
                &mut full,
                &mut short,
            );
            owned = full;
            crate::storage::buffer_retired::otherfile(full)
        } else {
            number != curbuf_live().number()
        };
        if other {
            *super::buffer_commands::no_wait() += 1;
        }
        if other
            && !force
            && curbuf_live().read(buf::WINDOWS) == 1
            && !super::ex_cmds_retired::buf_hide(curbuf_live().as_ptr())
            && crate::value::window::host::is_buffer_changed(curbuf_live())
            && reovim_cmd_autowrite(curbuf_live().as_ptr(), force) == 0
        {
            if *super::buffer_commands::confirm() != 0 && *super::buffer_commands::write() != 0 {
                reovim_cmd_dialog_changed(curbuf_live().as_ptr(), false);
            }
            if crate::value::window::host::is_buffer_changed(curbuf_live()) {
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
                set_current_cursor_line(line);
            }
            super::ex_cmds_retired::check_cursor_lnum(curwin_live().as_ptr());
            crate::command::ex_docmd_retired::beginline(id(11));
            id(9)
        } else {
            let flags = getfile_ecmd_flags(
                super::ex_cmds_retired::buf_hide(curbuf_live().as_ptr()),
                force,
            );
            if super::file_edit::do_ecmd(
                number,
                full,
                short,
                ptr::null_mut(),
                line,
                flags,
                curwin_live().as_ptr(),
            ) == 1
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

#[cfg(test)]
mod tests {
    use super::{
        format_write_error_slice, getfile_ecmd_flags, is_invalid_ex_file_args, wnext_target_index,
    };

    #[test]
    fn format_write_error_slice_handles_empty_normal_and_truncated_names() {
        let mut buf = [0u8; 64];
        let full = format_write_error_slice(
            &mut buf,
            b"E503: \"",
            b"dir",
            b"\" is not a file or writable device",
        );
        let msg = core::ffi::CStr::from_bytes_until_nul(&buf).expect("NUL-terminated");
        assert_eq!(msg.to_bytes(), b"E503: \"dir\" is not a file or writable device");
        assert_eq!(full, msg.to_bytes().len());

        let mut deleted_buf = [0u8; 64];
        format_write_error_slice(
            &mut deleted_buf,
            b"E143: Autocommands unexpectedly deleted new buffer ",
            b"",
            b"",
        );
        let deleted =
            core::ffi::CStr::from_bytes_until_nul(&deleted_buf).expect("NUL-terminated");
        assert_eq!(
            deleted.to_bytes(),
            b"E143: Autocommands unexpectedly deleted new buffer "
        );

        let mut small = [0u8; 10];
        let untruncated = format_write_error_slice(&mut small, b"E503: \"", b"abcdef", b"\"");
        assert_eq!(untruncated, 14);
        assert_eq!(small[9], 0);
        assert_eq!(&small[..9], b"E503: \"ab");
    }

    #[test]
    fn wnext_target_index_checks_second_command_byte_and_wraps() {
        assert_eq!(wnext_target_index(b"wnext", 2, 3), 5);
        assert_eq!(wnext_target_index(b"wn", 2, 1), 3);
        assert_eq!(wnext_target_index(b"wprevious", 5, 2), 3);
        assert_eq!(wnext_target_index(b"wNext", 5, 2), 3);
        assert_eq!(wnext_target_index(b"", 5, 2), 3);
        assert_eq!(wnext_target_index(b"wn", i32::MAX, 1), i32::MIN);
    }

    #[test]
    fn is_invalid_ex_file_args_matches_addr_and_arg_rules() {
        assert!(!is_invalid_ex_file_args(false, 0, 0));
        assert!(!is_invalid_ex_file_args(true, 0, 0));
        assert!(!is_invalid_ex_file_args(false, 1, 0));
        assert!(is_invalid_ex_file_args(true, 1, 0));
        assert!(is_invalid_ex_file_args(false, 1, 1));
        assert!(is_invalid_ex_file_args(false, 2, 0));
    }

    #[test]
    fn getfile_ecmd_flags_combines_hide_and_force_bits() {
        assert_eq!(getfile_ecmd_flags(false, false), 0);
        assert_eq!(getfile_ecmd_flags(true, false), 1);
        assert_eq!(getfile_ecmd_flags(false, true), 8);
        assert_eq!(getfile_ecmd_flags(true, true), 9);
    }
}
