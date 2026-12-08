//! Direct Rust implementations of collapsed `WindowHost` callbacks.
use super::*;
use core::ffi::c_void;

const K_UI_TABLINE: i32 = 2;
const K_UI_MULTIGRID: i32 = 6;
const HLF_E: i32 = 6;
const SHM_FILEINFO: i32 = b'F' as i32;
const SHM_MOD: i32 = b'm' as i32;
const SHM_RO: i32 = b'r' as i32;
const BCO_ENTER: i32 = 1;
const BCO_NOHELP: i32 = 4;
const OPT_LOCAL: i32 = 2;
const K_OPT_SCOPE_BUF: i32 = 2;
use crate::options::ids::{
    K_OPT_BUFHIDDEN, K_OPT_BUFTYPE, K_OPT_CMDHEIGHT, K_OPT_ICONSTRING, K_OPT_SWAPFILE,
    K_OPT_TITLESTRING, K_OPT_WINDOW,
};
const FIND_IDENT: i32 = 1;
const FIND_ANY: i32 = 1;
const FIND_DEFINE: i32 = 2;
const ACTION_SPLIT: i32 = 3;
const MAXLNUM: i32 = 0x7fff_ffff;
const ETYPE_MODELINE: i32 = 4;
const UV_FS_COPYFILE_FICLONE: i32 = 2;
const RE_MAGIC: i32 = 1;

/// Pure Safe Rust stable descending insertion sort by `i64` key.
fn sort_descending_by_key<T>(slice: &mut [T], key_of: impl Fn(&T) -> i64) {
    for i in 1..slice.len() {
        let key = key_of(&slice[i]);
        let mut j = i;
        while j > 0 && key_of(&slice[j - 1]) < key {
            slice.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// Pure Safe Rust classification of Unix FIFO/socket/`/dev/fd/N` paths.
fn classify_fifo_perm(perm: i32, path_bytes: Option<&[u8]>) -> bool {
    if perm < 0 {
        return false;
    }
    let ftype = perm & 0o170000;
    if ftype == 0o010000 || ftype == 0o140000 {
        return true;
    }
    if ftype == 0o020000
        && let Some(bytes) = path_bytes
        && let Some(rest) = bytes.strip_prefix(b"/dev/fd/")
        && !rest.is_empty()
        && rest.iter().all(u8::is_ascii_digit)
        && (rest.len() > 1 || !matches!(rest[0], b'0' | b'1' | b'2'))
    {
        return true;
    }
    false
}

/// Pure Safe Rust formatter for relative position text (`All`/`Bot`/`Top`/`NN%`).
fn format_relative_position_text(kind: i32, percentage: i32) -> String {
    match kind {
        0 => "All".to_string(),
        1 => "Bot".to_string(),
        2 => "Top".to_string(),
        _ => format!("{:>3}", format!("{percentage}%")),
    }
}

/// Pure Safe Rust formatter for argument list position text.
fn format_arguments_text(invalid: bool, position: i32, count: i32) -> String {
    if invalid {
        format!(" (({position}) of {count})")
    } else {
        format!(" ({position} of {count})")
    }
}

/// Pure Safe Rust formatter for fileinfo line/percentage text.
fn fileinfo_lines_text(current: i64, count: i64, percent: i32, ruler: bool) -> String {
    if ruler {
        if count == 1 {
            format!("{count} line --{percent}%--")
        } else {
            format!("{count} lines --{percent}%--")
        }
    } else {
        format!("line {current} of {count} --{percent}%-- col ")
    }
}

fn copy_cstr_into(dst: &mut [u8], src: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let n = src.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&src[..n]);
    dst[n] = 0;
    n
}

#[inline]
fn emit_emsg(msg: &CStr) {
    // SAFETY: `CStr` is guaranteed NUL-terminated; called on the editor main thread.
    unsafe {
        crate::message::emsg(msg.as_ptr().cast());
    }
}

#[inline]
fn emit_msg(msg: &CStr, attr: i32) {
    // SAFETY: `CStr` is guaranteed NUL-terminated; called on the editor main thread.
    unsafe {
        crate::message::reovim_msg(msg.as_ptr().cast(), attr);
    }
}

#[inline]
fn emit_fmt_msg(msg: &str, is_err: bool) {
    let bytes = msg.as_bytes();
    let mut stack = [0u8; 512];
    if bytes.len() < stack.len() {
        stack[..bytes.len()].copy_from_slice(bytes);
        stack[bytes.len()] = 0;
        if let Ok(cstr) = CStr::from_bytes_until_nul(&stack) {
            if is_err {
                emit_emsg(cstr);
            } else {
                emit_msg(cstr, 0);
            }
        }
    } else {
        let mut owned = Vec::with_capacity(bytes.len() + 1);
        owned.extend_from_slice(bytes);
        owned.push(0);
        if let Ok(cstr) = CStr::from_bytes_until_nul(&owned) {
            if is_err {
                emit_emsg(cstr);
            } else {
                emit_msg(cstr, 0);
            }
        }
    }
}

pub mod host_fns {
    use super::*;
    // --- Window-internal circular callbacks ---
    #[inline]
    pub(crate) fn buffer_type_live(
        b: reovim_base::typed_refs::LiveBuffer<'_>,
        terminal: bool,
    ) -> bool {
        // SAFETY: `b` is a live `buf_T` on the editor main thread.
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_type(
                b.as_ptr(),
                if terminal { 3 } else { 2 },
            )
        }
    }
    #[inline]
    pub(crate) fn prompt(b: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
        // SAFETY: `b` is a live `buf_T` on the editor main thread.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_type(b.as_ptr(), 4) }
    }
    pub(crate) use super::frame::reovim_buf_hide as buffer_hide;
    pub(crate) use super::frame::reovim_do_autochdir as autochdir;
    #[inline]
    pub(crate) fn new_buffer() -> *mut c_void {
        super::frame::buflist_new(None, None, 1, super::LISTED_BUFFER_CREATION_FLAG)
    }
    #[inline]
    pub(crate) fn goto_buffer(number: i32) {
        super::frame::do_buffer_ext(
            super::GOTO_BUFFER_ACTION,
            super::BUFFER_FIRST_START,
            super::BUFFER_FORWARD,
            number,
            0,
        );
    }
    pub(crate) use super::frame::reovim_buflist_findnr as find_buffer;
    #[inline]
    pub(crate) fn edit_alternate(number: i32) {
        super::frame::buflist_getfile(number, 0, super::GETFILE_ALT, 0);
    }
    #[inline]
    pub(crate) fn find_filename_buffer(name: &CStr) -> *mut c_void {
        super::frame::buflist_findname_exp(Some(name))
    }
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_init_tick as init_changedtick;
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_reset_title as reset_title;

    // --- Pure Rust / Filesystem / Paths / SHA256 / Environment / Time / Allocation ---
    pub(crate) use crate::filesystem::operations::reovim_os_dirname as dirname;
    #[inline]
    pub(crate) fn chdir(path: &CStr) -> i32 {
        // SAFETY: `path` is a valid NUL-terminated directory path on the editor main thread.
        unsafe { crate::filesystem::executable::reovim_os_chdir(path.as_ptr().cast(), 0) }
    }
    pub(crate) use crate::filesystem::reovim_os_fileid as file_id;
    pub(crate) use crate::paths::native::fnamecmp as compare_filename;
    #[inline]
    pub(crate) fn full_name(name: &CStr) -> *mut u8 {
        // SAFETY: `name` is a valid NUL-terminated filename string on the editor main thread.
        unsafe { crate::paths::full_name_save(name.as_ptr().cast_mut().cast(), cfg!(unix)) }
    }
    #[inline]
    pub(crate) fn slash_adjust(name: &mut [u8]) {
        #[cfg(windows)]
        if name.last() == Some(&0) {
            // SAFETY: `name` is a writable NUL-terminated filename buffer.
            unsafe {
                crate::paths::native::slash_adjust(name.as_mut_ptr());
            }
        }
        #[cfg(not(windows))]
        {
            let _ = name;
        }
    }
    pub(crate) use crate::paths::after_pathsep as after_path_separator;
    pub(crate) use crate::paths::path_tail as title_path_tail;
    #[inline]
    pub(crate) fn buffer_home_replace(
        buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
        name: Option<&CStr>,
        output: &mut [u8],
    ) {
        let buf_ptr = buffer.map_or(ptr::null(), |b| b.as_ptr().cast_const());
        let name_ptr = name.map_or(ptr::null_mut(), |n| n.as_ptr().cast_mut().cast());
        // SAFETY: `buf_ptr` is null or a live `buf_T`, `name_ptr` is null or NUL-terminated, and `output` is writable for `output.len()` bytes.
        unsafe {
            crate::environment::home::home_replace_c(
                buf_ptr,
                name_ptr,
                output.as_mut_ptr(),
                output.len(),
                true,
            );
        }
    }
    pub(crate) use crate::filesystem::descriptors::reovim_os_close as close_file;
    pub(crate) use crate::filesystem::descriptors::reovim_os_close as write_close_descriptor;
    pub(crate) use crate::filesystem::descriptors::reovim_os_open as open_file;
    pub(crate) use crate::filesystem::executable::reovim_os_nodetype as node_type;
    pub(crate) use crate::filesystem::operations::reovim_os_remove as remove_file;
    pub(crate) use crate::filesystem::reovim_os_fileinfo as file_info;
    pub(crate) use crate::filesystem::reovim_os_fileinfo_hardlinks as file_hardlinks;
    pub(crate) use crate::filesystem::reovim_os_fileinfo_id_equal as file_info_same;
    pub(crate) use crate::filesystem::reovim_os_fileinfo_link as file_info_link;
    pub(crate) use crate::filesystem::reovim_os_getperm as get_permissions;
    pub(crate) use crate::filesystem::reovim_os_isdir as is_directory;
    pub(crate) use crate::filesystem::reovim_os_path_exists as file_exists;
    #[inline]
    pub(crate) fn copy_file(name: &CStr, backup: &CStr) -> i32 {
        // SAFETY: `name` and `backup` are valid NUL-terminated C path strings.
        unsafe {
            crate::filesystem::operations::reovim_os_copy(
                name.as_ptr().cast_mut().cast(),
                backup.as_ptr().cast_mut().cast(),
                UV_FS_COPYFILE_FICLONE,
            )
        }
    }
    pub(crate) use crate::filesystem::operations::reovim_os_setperm as set_permissions;
    #[inline]
    pub(crate) fn set_file_owner(name: &CStr, owner: u64, group: u64) -> i32 {
        // SAFETY: `name` is a valid NUL-terminated C path string.
        unsafe {
            crate::filesystem::operations::reovim_os_chown(
                name.as_ptr().cast_mut().cast(),
                owner as _,
                group as _,
            )
        }
    }
    #[inline]
    pub(crate) fn set_descriptor_owner(fd: i32, owner: u64, group: u64) -> i32 {
        // SAFETY: `fchown` syscall wrapper taking scalar `fd`/`uid`/`gid` on the main thread.
        unsafe { crate::filesystem::operations::reovim_os_fchown(fd, owner as _, group as _) }
    }
    pub(crate) use crate::filesystem::operations::reovim_os_file_settime as set_file_times;
    #[inline]
    pub(crate) fn set_file_acl(name: *mut u8, acl: *mut c_void) {
        crate::filesystem::attributes::reovim_os_set_acl(name, acl)
    }
    #[inline]
    pub(crate) fn write_get_acl(name: *mut u8) -> *mut c_void {
        crate::filesystem::attributes::reovim_os_get_acl(name)
    }
    #[inline]
    pub(crate) fn write_free_acl(acl: *mut c_void) {
        crate::filesystem::attributes::reovim_os_free_acl(acl)
    }
    #[inline]
    pub(crate) fn file_is_writable(name: &CStr) -> bool {
        // SAFETY: `name` is a valid NUL-terminated C path string.
        unsafe {
            crate::filesystem::reovim_os_file_is_writable(name.as_ptr().cast_mut().cast()) != 0
        }
    }
    #[inline]
    pub(crate) fn mkdir_backup(path: &CStr, failed: &mut *mut u8) -> i32 {
        // SAFETY: `path` is a valid NUL-terminated C path string and `failed` is a valid out-pointer.
        unsafe {
            crate::filesystem::operations::reovim_os_mkdir_recurse(
                path.as_ptr().cast_mut().cast(),
                0o755,
                failed,
                ptr::null_mut(),
                b'/',
            )
        }
    }
    pub(crate) use crate::codec::sha256::reovim_sha256_finish as write_hash_finish;
    pub(crate) use crate::codec::sha256::reovim_sha256_start as write_hash_start;
    pub(crate) use crate::codec::sha256::reovim_sha256_update as write_hash_update;
    pub(crate) use crate::text::vim_strsize as list_text_width;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_min_vim_version as vim_version;
    #[inline]
    pub(crate) fn no_name() -> *mut u8 {
        c"[No Name]".as_ptr().cast_mut().cast()
    }
    #[inline]
    pub(crate) fn buffer_label(label: i32) -> *mut u8 {
        let s = match label {
            0 => c"[Quickfix List]",
            1 => c"[Location List]",
            2 => c"[Command Line]",
            3 => c"[Prompt]",
            _ => c"[Scratch]",
        };
        s.as_ptr().cast_mut().cast()
    }
    #[inline]
    pub(crate) fn write_error_message(kind: i32) -> &'static str {
        if kind == 0 {
            "is not a file or writable device"
        } else {
            "is a directory"
        }
    }
    #[inline]
    pub(crate) fn format_relative_position(out: &mut [u8], kind: i32, percentage: i32) -> i32 {
        let text = format_relative_position_text(kind, percentage);
        copy_cstr_into(out, text.as_bytes()) as i32
    }
    #[inline]
    pub(crate) fn format_arguments(
        out: &mut [u8],
        invalid: bool,
        position: i32,
        count: i32,
    ) -> i32 {
        let text = format_arguments_text(invalid, position, count);
        copy_cstr_into(out, text.as_bytes()) as i32
    }
    #[inline]
    pub(crate) fn fileinfo_lines(
        output: &mut [u8],
        current: i64,
        count: i64,
        percent: i32,
        ruler: bool,
    ) -> usize {
        let text = fileinfo_lines_text(current, count, percent, ruler);
        copy_cstr_into(output, text.as_bytes())
    }
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn list_format_entry(
        text: &mut [u8],
        number: i32,
        listed: i32,
        selected: i32,
        active: i32,
        readonly: i32,
        changed: i32,
        name: &str,
    ) -> usize {
        let formatted = format!(
            "{number:3}{}{}{}{}{} \"{name}\"",
            listed as u8 as char,
            selected as u8 as char,
            active as u8 as char,
            readonly as u8 as char,
            changed as u8 as char,
        );
        copy_cstr_into(text, formatted.as_bytes())
    }
    #[inline]
    pub(crate) fn list_format_line(text: &mut [u8], line: i64) {
        let formatted = format!("line {line}");
        copy_cstr_into(text, formatted.as_bytes());
    }
    #[inline]
    pub(crate) fn write_message_conversion_line(io_buf: &mut [u8], line: i32) {
        let existing = io_buf.iter().position(|&b| b == 0).unwrap_or(io_buf.len());
        let added = format!(" in line {line};");
        if existing < io_buf.len() {
            copy_cstr_into(&mut io_buf[existing..], added.as_bytes());
        }
    }

    // --- Messages & Errors ---
    #[inline]
    pub(crate) fn error(kind: i32, text: &str) {
        match kind {
            0 => emit_fmt_msg(&format!("E15: Invalid expression: \"{text}\""), true),
            1 => emit_emsg(c"E1308: Cannot resize a window in another tab page"),
            2 => emit_emsg(c"E957: Invalid window number"),
            3 => emit_emsg(c"E855: Autocommands caused command to abort"),
            4 => emit_emsg(c"E1513: Cannot switch buffer. 'winfixbuf' is enabled"),
            _ => emit_emsg(c"E36: Not enough room"),
        }
    }
    #[inline]
    pub(crate) fn winfixbuf_error() {
        emit_emsg(c"E1513: Cannot switch buffer. 'winfixbuf' is enabled");
    }
    #[inline]
    pub(crate) fn clear_keep_msg() {
        // SAFETY: Passing null clears `keep_msg` on the editor main thread.
        unsafe { crate::message::reovim_set_keep_msg(ptr::null(), 0) }
    }
    #[inline]
    pub(crate) fn cmdwin_error() {
        emit_emsg(c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits");
    }
    pub(crate) use crate::message::reovim_msg_ui_flush as message_flush;
    #[inline]
    pub(crate) fn move_error(kind: i32) {
        match kind {
            0 => emit_emsg(c"E5602: Cannot exchange or rotate float"),
            1 => emit_emsg(c"E443: Cannot rotate when another window is split"),
            2 => {
                // SAFETY: Static NUL-terminated CStr on the editor main thread.
                unsafe {
                    crate::message::reovim_iemsg(
                        c"INTERNAL: trying to move a window into another frame"
                            .as_ptr()
                            .cast(),
                    );
                }
            }
            _ => emit_emsg(c"E442: Can't split topleft and botright at the same time"),
        }
    }
    #[inline]
    pub(crate) fn close_others_message(kind: i32) {
        match kind {
            0 => emit_emsg(c"E5601: Cannot close window, only floating window would remain"),
            1 => emit_msg(c"Already only one window", 0),
            _ => emit_emsg(c"E445: Other window contains changes"),
        }
    }
    #[inline]
    pub(crate) fn close_error(kind: i32) {
        match kind {
            0 => emit_emsg(c"E444: Cannot close last window"),
            1 => emit_emsg(c"E813: Cannot close autocmd window"),
            2 => emit_emsg(c"E814: Cannot close window, only autocmd window would remain"),
            3 => emit_emsg(c"E5601: Cannot close window, only floating window would remain"),
            _ => {
                // SAFETY: Static NUL-terminated CStr on the editor main thread.
                unsafe {
                    crate::message::reovim_internal_error(c"win_close_othertab()".as_ptr().cast());
                }
            }
        }
    }
    #[inline]
    pub(crate) fn window_command_error(kind: i32, number: i32) {
        match kind {
            0 => emit_emsg(c"E23: No alternate file"),
            1 => emit_fmt_msg(&format!("E92: Buffer {number} not found"), true),
            _ => emit_emsg(c"E441: There is no preview window"),
        }
    }
    #[inline]
    pub(crate) fn buffer_write_error() {
        emit_emsg(c"E382: Cannot write, 'buftype' option is set");
    }
    #[inline]
    pub(crate) fn modified_buffer_error(running: bool, number: Option<i32>) {
        if running {
            emit_emsg(c"E948: Job still running (add ! to end the job)");
        } else if let Some(number) = number {
            emit_fmt_msg(
                &format!("E89: No write since last change for buffer {number} (add ! to override)"),
                true,
            );
        } else {
            emit_emsg(c"E37: No write since last change (add ! to override)");
        }
    }
    #[inline]
    pub(crate) fn write_changed_warning() {
        emit_msg(
            c"WARNING: The file has been changed since reading it!!!",
            HLF_E,
        );
    }
    #[inline]
    pub(crate) fn pattern_error(match_kind: i32, pattern: &str) {
        let msg = if match_kind == -2 {
            format!("E93: More than one match for {pattern}")
        } else {
            format!("E94: No matching buffer for {pattern}")
        };
        emit_fmt_msg(&msg, true);
    }
    #[inline]
    pub(crate) fn empty_buffer_error() {
        emit_emsg(c"E90: Cannot unload last buffer");
    }
    #[inline]
    pub(crate) fn duplicate_buffer_name_error() {
        emit_emsg(c"E95: Buffer with this name already exists");
    }
    #[inline]
    pub(crate) fn buffer_delete_error(io_buf: &mut [u8], action: i32) {
        let msg: &[u8] = if action == super::UNLOAD_BUFFER_ACTION {
            b"E515: No buffers were unloaded"
        } else if action == super::DELETE_BUFFER_ACTION {
            b"E516: No buffers were deleted"
        } else {
            b"E517: No buffers were wiped out"
        };
        copy_cstr_into(io_buf, msg);
    }
    #[inline]
    pub(crate) fn buffer_delete_report(action: i32, count: i32) {
        let verb = if action == super::UNLOAD_BUFFER_ACTION {
            "unloaded"
        } else if action == super::DELETE_BUFFER_ACTION {
            "deleted"
        } else {
            "wiped out"
        };
        let noun = if count == 1 { "buffer" } else { "buffers" };
        emit_fmt_msg(&format!("{count} {noun} {verb}"), false);
    }
    #[inline]
    pub(crate) fn buffer_autocommand_abort() {
        emit_emsg(c"E855: Autocommands caused command to abort");
    }
    #[inline]
    pub(crate) fn fileinfo_message(text: &CStr) {
        emit_msg(text, 0);
    }
    #[inline]
    pub(crate) fn fileinfo_truncate(text: &CStr) -> *mut u8 {
        // SAFETY: `text` is a valid NUL-terminated C string on the editor main thread.
        unsafe { crate::message::reovim_msg_trunc(text.as_ptr().cast_mut().cast(), false, 0) }
    }
    #[inline]
    pub(crate) fn fileinfo_keep_message(text: &CStr) {
        // SAFETY: `text` is a valid NUL-terminated C string on the editor main thread.
        unsafe { crate::message::reovim_set_keep_msg(text.as_ptr().cast_mut().cast(), 0) }
    }
    #[inline]
    pub(crate) fn list_message_kind() {
        // SAFETY: Static NUL-terminated CStr on the editor main thread.
        unsafe { crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast()) }
    }
    #[inline]
    pub(crate) fn list_message_newline() {
        // SAFETY: Emits newline character on the editor main thread.
        unsafe { crate::message::msg_putchar(b'\n' as i32) }
    }
    #[inline]
    pub(crate) fn list_message_output(text: &CStr) {
        // SAFETY: `text` is a valid NUL-terminated C string on the editor main thread.
        unsafe {
            crate::message::reovim_msg_outtrans(text.as_ptr().cast_mut().cast(), 0, false);
        }
    }
    #[inline]
    pub(crate) fn switch_buffer_error(kind: i32, count: i32, fnum: i32, fname: &str) {
        match kind {
            0 => emit_emsg(c"E84: No modified buffer found"),
            1 => emit_emsg(c"E85: There is no listed buffer"),
            2 => emit_fmt_msg(&format!("E86: Buffer {count} does not exist"), true),
            3 => emit_emsg(c"E87: Cannot go beyond last buffer"),
            4 => emit_emsg(c"E88: Cannot go before first buffer"),
            5 => emit_fmt_msg(
                &format!("E89: No write since last change for buffer {fnum} (add ! to override)"),
                true,
            ),
            6 => emit_fmt_msg(
                &format!("E89: {fname} will be killed (add ! to override)"),
                true,
            ),
            7 => emit_emsg(c"E1546: Cannot switch to a closing buffer"),
            _ => {}
        }
    }
    #[inline]
    pub(crate) fn write_initial_error(longname: bool) {
        if longname {
            emit_emsg(c"E75: Name too long");
        } else {
            emit_emsg(c"E749: Empty buffer");
        }
    }
    #[inline]
    pub(crate) fn write_interrupt_message() {
        // SAFETY: Static NUL-terminated literal passed to editor message subsystem on the main thread.
        unsafe {
            crate::message::reovim_msg(c"Interrupted".as_ptr().cast(), 0);
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        }
    }
    #[inline]
    pub(crate) fn write_message_success() -> *mut u8 {
        // SAFETY: Static NUL-terminated literals and editor `IO_BUFFER` on the main thread.
        unsafe {
            crate::message::reovim_msg_progress(
                super::IO_BUFFER,
                c"bufwrite".as_ptr().cast(),
                c"success".as_ptr().cast(),
                0,
                true,
                true,
            )
        }
    }
    #[inline]
    pub(crate) fn write_damage_warning() {
        // SAFETY: Static NUL-terminated literals passed to editor message subsystem on the main thread.
        unsafe {
            crate::message::reovim_msg_puts_hl(
                c"\nWARNING: Original file may be lost or damaged\n"
                    .as_ptr()
                    .cast(),
                HLF_E,
                true,
            );
            crate::message::reovim_msg_puts_hl(
                c"don't quit the editor until the file is successfully written!"
                    .as_ptr()
                    .cast(),
                HLF_E,
                true,
            );
        }
    }
    #[inline]
    pub(crate) fn confirm_changed_write() -> i32 {
        // SAFETY: Static NUL-terminated prompt passed to editor input subsystem on the main thread.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_prompt_ask_yesno(
                c"Do you really want to write to it".as_ptr().cast(),
            )
        }
    }

    // --- Autocmds ---
    #[inline]
    fn apply_autocmd_buf(event: i32, buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>) {
        let buf_ptr = buf.map_or(ptr::null_mut(), |b| b.as_ptr());
        // SAFETY: `buf_ptr` is null or a live `buf_T` on the editor main thread.
        unsafe {
            crate::autocmd::apply_autocmds(event, ptr::null(), ptr::null(), false, buf_ptr);
        }
    }
    #[inline]
    pub(crate) fn autocmd(event: i32) {
        apply_autocmd_buf(event, super::host::curbuf_live());
    }
    #[inline]
    pub(crate) fn autocmd_null(event: i32) {
        apply_autocmd_buf(event, None);
    }
    #[inline]
    pub(crate) fn autocmd_named(
        event: i32,
        name: Option<&CStr>,
        b: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    ) {
        let name_ptr = name.map_or(ptr::null(), |n| n.as_ptr().cast());
        let buf_ptr = b.map_or(ptr::null_mut(), |buf| buf.as_ptr());
        // SAFETY: `name_ptr` is null or NUL-terminated and `buf_ptr` is null or a live `buf_T` on the main thread.
        unsafe {
            crate::autocmd::apply_autocmds(event, name_ptr, name_ptr, false, buf_ptr);
        }
    }
    #[inline]
    pub(crate) fn stdin_post(status: &mut i32) {
        // SAFETY: Runs on the editor main thread with a valid `&mut i32` status out-parameter.
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply_retval(
                107, // EVENT_STDINREADPOST
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                *super::host::current_buf(),
                status,
            );
        }
    }
    #[inline]
    pub(crate) fn buffer_event_retval(
        event: i32,
        buffer: reovim_base::typed_refs::LiveBuffer<'_>,
        status: &mut i32,
    ) {
        // SAFETY: `buffer` is a live `buf_T` and `status` is a writable `i32` on the main thread.
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply_retval(
                event,
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                buffer.as_ptr(),
                status,
            );
        }
    }
    #[inline]
    pub(crate) fn write_event(
        event: i32,
        name: Option<&CStr>,
        io: Option<&CStr>,
        buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
        args: Option<reovim_base::typed_refs::LiveExarg<'_>>,
    ) -> bool {
        let name_ptr = name.map_or(ptr::null_mut(), |n| n.as_ptr().cast_mut().cast());
        let io_ptr = io.map_or(ptr::null_mut(), |n| n.as_ptr().cast_mut().cast());
        let buf_ptr = buffer.map_or(ptr::null_mut(), |b| b.as_ptr());
        let args_ptr = args.map_or(ptr::null_mut(), |a| a.as_ptr());
        // SAFETY: All pointer arguments are either null or validated live refs/CStr on the editor main thread.
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply_exarg(
                event, name_ptr, io_ptr, false, buf_ptr, args_ptr,
            )
        }
    }

    // --- UI / Screen / Compositor / Grid ---
    #[inline]
    fn ui_has(ext: i32) -> bool {
        // SAFETY: Main-thread UI extension capability query.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_has(ext) }
    }
    #[inline]
    pub(crate) fn ui_tabline() -> bool {
        ui_has(K_UI_TABLINE)
    }
    #[inline]
    pub(crate) fn multigrid() -> bool {
        ui_has(K_UI_MULTIGRID)
    }
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_check_cursor_grid as check_cursor_grid;
    #[inline]
    pub(crate) fn redraw_live(w: Option<reovim_base::typed_refs::LiveWindow<'_>>) {
        // SAFETY: `w` is `None` (redraw all) or a live `win_T` on the editor main thread.
        unsafe {
            if let Some(win) = w {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
                    win.as_ptr(),
                    crate::value::window::UPDATE_INVALID,
                );
            } else {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(
                    crate::value::window::UPDATE_INVALID,
                );
            }
        }
    }
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_layers_adjust as adjust_layers;
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_remove_grid as remove_grid;
    #[inline]
    pub(crate) fn comp_col() {
        // SAFETY: Recomputes window/screen columns on the editor main thread.
        unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col() }
    }
    pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_set_must_redraw as must_redraw;
    pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_showmode as showmode;
    #[inline]
    pub(crate) fn put_grid(
        g: reovim_base::typed_refs::LiveScreenGridMut<'_>,
        row: i32,
        col: i32,
        height: i32,
        width: i32,
        valid: bool,
    ) {
        // SAFETY: `g` is a live writable `ScreenGrid` on the editor main thread.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_put_grid(
                g.as_ptr().cast(),
                row,
                col,
                height,
                width,
                valid,
                false,
            );
        }
    }
    #[inline]
    pub(crate) fn adjust_grid(
        g: reovim_base::typed_refs::LiveScreenGrid<'_>,
        r: &mut i32,
        c: &mut i32,
    ) -> *mut c_void {
        // SAFETY: `g` is a live `ScreenGrid` and `r`/`c` are writable references on the main thread.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_adjust(g.as_ptr().cast(), r, c).cast()
        }
    }

    // --- Options ---
    #[inline]
    pub(crate) fn set_ch(n: i64) {
        // SAFETY: Scalar `cmdheight` option update on the editor main thread.
        unsafe {
            crate::options::reovim_set_option_value(
                K_OPT_CMDHEIGHT,
                crate::options::OptionValue {
                    kind: 1, // kOptValTypeNumber
                    data: crate::options::OptionData { number: n },
                },
                0,
            );
        }
    }
    #[inline]
    pub(crate) fn preview_buffer_wipe(b: reovim_base::typed_refs::LiveBuffer<'_>) {
        // SAFETY: `b` is a live `buf_T` on the editor main thread.
        unsafe {
            crate::options::reovim_set_option_direct_for(
                K_OPT_BUFHIDDEN,
                crate::options::OptionValue {
                    kind: 2, // kOptValTypeString
                    data: crate::options::OptionData {
                        string: crate::options::OptionString {
                            data: c"wipe".as_ptr().cast_mut().cast(),
                            size: 4,
                        },
                    },
                },
                OPT_LOCAL,
                0,
                K_OPT_SCOPE_BUF,
                b.as_ptr(),
            );
        }
    }
    #[inline]
    pub(crate) fn scratch_options() {
        // SAFETY: Static NUL-terminated option values applied to the current buffer on the main thread.
        unsafe {
            crate::options::reovim_set_option_value_give_err(
                K_OPT_BUFHIDDEN,
                crate::options::OptionValue {
                    kind: 2,
                    data: crate::options::OptionData {
                        string: crate::options::OptionString {
                            data: c"hide".as_ptr().cast_mut().cast(),
                            size: 4,
                        },
                    },
                },
                OPT_LOCAL,
            );
            crate::options::reovim_set_option_value_give_err(
                K_OPT_BUFTYPE,
                crate::options::OptionValue {
                    kind: 2,
                    data: crate::options::OptionData {
                        string: crate::options::OptionString {
                            data: c"nofile".as_ptr().cast_mut().cast(),
                            size: 6,
                        },
                    },
                },
                OPT_LOCAL,
            );
            crate::options::reovim_set_option_value_give_err(
                K_OPT_SWAPFILE,
                crate::options::OptionValue {
                    kind: 0, // kOptValTypeBoolean
                    data: crate::options::OptionData { boolean: 0 },
                },
                OPT_LOCAL,
            );
        }
    }
    pub(crate) use crate::options::lifecycle::reovim_win_copy_options as copy_win_options;
    pub(crate) use crate::options::reovim_clear_winopt as clear_options;
    pub(crate) use crate::options::reovim_copy_winopt as copy_options_raw;
    pub(crate) use crate::options::reovim_get_scrolloff_value as scrolloff;
    #[inline]
    pub(crate) fn window_was_set() -> bool {
        // SAFETY: Main-thread option query.
        unsafe { crate::options::lifecycle::reovim_option_was_set(K_OPT_WINDOW) }
    }
    pub(crate) use crate::options::lifecycle::reovim_get_bkc_flags as write_get_backup_options;
    #[inline]
    pub(crate) fn copy_buffer_options(b: reovim_base::typed_refs::LiveBuffer<'_>) {
        // SAFETY: `b` is a live `buf_T` on the editor main thread.
        unsafe { crate::options::reovim_buf_copy_options(b.as_ptr(), BCO_ENTER | BCO_NOHELP) }
    }
    pub(crate) use crate::options::reovim_buf_copy_options as copy_buffer_options_flags;
    #[inline]
    fn shortmess_flag(flag: i32) -> bool {
        // SAFETY: Main-thread `'shortmess'` option flag query.
        unsafe { crate::options::reovim_shortmess(flag) }
    }
    #[inline]
    pub(crate) fn fileinfo_silent() -> bool {
        shortmess_flag(SHM_FILEINFO)
    }
    #[inline]
    pub(crate) fn shortmessage_modified() -> bool {
        shortmess_flag(SHM_MOD)
    }
    #[inline]
    pub(crate) fn shortmessage_readonly() -> bool {
        shortmess_flag(SHM_RO)
    }
    pub(crate) use crate::options::reovim_do_set as modeline_do_set;
    pub(crate) use crate::options::reovim_shortmess as write_shortmessage;
    #[inline]
    pub(crate) unsafe fn backup_option_part(dirs: *mut *mut u8, out: *mut u8) -> usize {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::options::reovim_copy_option_part(
                dirs,
                out,
                1024,
                c",".as_ptr().cast_mut().cast(),
            )
        }
    }
    pub(crate) use crate::options::reovim_get_fileformat_force as write_file_format;
    #[inline]
    pub(crate) fn parse_highlights(w: reovim_base::typed_refs::LiveWindow<'_>) {
        // SAFETY: `w` is a live `win_T` on the editor main thread.
        unsafe {
            crate::options::reovim_parse_winhl_opt(ptr::null(), w.as_ptr());
        }
    }

    // --- Marks (via self.marks_host — ZERO extern statics!) ---
    #[inline]
    pub(crate) fn set_jumpmark() {
        // SAFETY: Records the `'` jump mark on the current window/buffer on the main thread.
        unsafe {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setmark(b'\'' as i32);
        }
    }
    pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_copy_jumplist as copy_jumps;
    pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_free_jumplist as free_jumps;
    #[inline]
    pub(crate) fn restore_mark_view(m: reovim_base::typed_refs::LiveFMark<'_>) {
        // SAFETY: `m` is a live `fmark_T` on the editor main thread.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_m_view_restore(m.as_ptr().cast()) }
    }
    pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_fmarks_check_names as check_mark_names;
    #[inline]
    pub(crate) fn clear_buffer_mark(m: reovim_base::typed_refs::LiveFMarkMut<'_>) {
        // SAFETY: `m` is a live writable `fmark_T` on the editor main thread.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_m_clear_fmark(m.as_ptr().cast(), 0) }
    }
    #[inline]
    pub(crate) fn clear_all_buffer_marks(b: reovim_base::typed_refs::LiveBuffer<'_>) {
        // SAFETY: `b` is a live `buf_T` on the editor main thread.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_m_clrallmarks(b.as_ptr(), 0) }
    }
    pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_set_last_cursor as buffer_set_last_cursor;

    // --- Diff ---
    pub(crate) use crate::upcalls_l2::reovim_upcall_l2_diff_mode_buf as buffer_diffmode;
    pub(crate) use crate::upcalls_l4_display::reovim_upcall_l4d_diff_buf_add as add_buffer_diff;

    // --- Fold ---
    pub(crate) use crate::upcalls_l2::reovim_upcall_l2_fold_clear as clear_folds;
    pub(crate) use crate::upcalls_l2::reovim_upcall_l2_fold_copy_state as copy_folding;
    pub(crate) use crate::upcalls_l2::reovim_upcall_l2_fold_deepest_window as deepest_nesting;
    pub(crate) use crate::upcalls_l2::reovim_upcall_l2_fold_delete_tree as delete_folds;
    pub(crate) use crate::upcalls_l2::reovim_upcall_l2_fold_init as init_folds;
    #[inline]
    pub(crate) fn clone_folds<SrcTag, DstTag>(
        source: reovim_base::typed_refs::LiveRef<'_, SrcTag>,
        src_field: reovim_base::typed_refs::FieldOffset<SrcTag, c_void>,
        target: &mut reovim_base::typed_refs::LiveRefMut<'_, DstTag>,
        dst_field: reovim_base::typed_refs::FieldOffset<DstTag, c_void>,
    ) {
        // SAFETY: `source` and `target` are live editor structs whose fold fields are valid `garray_T`.
        unsafe {
            crate::upcalls_l2::reovim_upcall_l2_fold_clone(
                source.field_ptr(src_field).cast(),
                target.field_ptr(dst_field).cast(),
            )
        }
    }
    pub(crate) use crate::upcalls_l2::reovim_upcall_l2_fold_update_all as update_all_folds;

    // --- Storage: Memline, Change, Undo, Updates ---
    #[inline]
    pub(crate) fn delete_first_line() {
        // SAFETY: Deletes line 1 of the current buffer on the editor main thread.
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_ml_delete_current(1, 0);
        }
    }
    #[inline]
    pub(crate) fn delete_buffer_line(line: i32) {
        // SAFETY: Deletes `line` of the current buffer on the editor main thread.
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_ml_delete_current(line, 0);
        }
    }
    #[inline]
    pub(crate) fn deleted_lines(count: i32) {
        // SAFETY: Updates marks/folds for `count` deleted lines in the current buffer on the main thread.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_change_line_marks(1, count, true) }
    }
    #[inline]
    pub(crate) fn unchanged_buffer(buffer: reovim_base::typed_refs::LiveBuffer<'_>) {
        // SAFETY: `buffer` is a live `buf_T` on the editor main thread.
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_change_unchanged(
                buffer.as_ptr(),
                true,
                true,
            )
        }
    }
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_change_modified as mark_buffer_changed;
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_change_save_format as buffer_save_ff;
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_change_unchanged as unchanged_buffer_full;
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_storage_set_name as memline_setname;
    #[inline]
    pub(crate) fn close_memline(buffer: reovim_base::typed_refs::LiveBuffer<'_>) {
        // SAFETY: `buffer` is a live `buf_T` on the editor main thread.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_storage_close(buffer.as_ptr(), 1) }
    }
    #[inline]
    pub(crate) fn memline_timestamp(buffer: reovim_base::typed_refs::LiveBuffer<'_>) {
        // SAFETY: `buffer` is a live `buf_T` on the editor main thread.
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_storage_update_header(buffer.as_ptr(), 0)
        }
    }
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_storage_file_in_directory as file_in_directory;
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_storage_percent_name as percent_swap_name;
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_storage_preserve as write_preserve;
    #[inline]
    pub(crate) fn sync_undo() {
        // SAFETY: Synchronizes the current buffer's undo tree on the editor main thread.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_undo_sync(false) }
    }
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_undo_clear_and_free as clear_buffer_undo;
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_undo_save_number as write_undo_save_number;
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_undo_unchanged as write_undo_unchanged;
    #[inline]
    pub(crate) fn write_undo(buffer: reovim_base::typed_refs::LiveBuffer<'_>, hash: &mut [u8; 32]) {
        // SAFETY: `buffer` is a live `buf_T` and `hash` is a 32-byte SHA-256 digest buffer on the main thread.
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_undo_write_file(
                ptr::null(),
                false,
                buffer.as_ptr(),
                hash.as_mut_ptr(),
            )
        }
    }
    #[inline]
    pub(crate) fn notify_buffer_unload(buffer: reovim_base::typed_refs::LiveBuffer<'_>) {
        // SAFETY: `buffer` is a live `buf_T` on the editor main thread.
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_update_unload(buffer.as_ptr(), false)
        }
    }
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_update_free as free_buffer_callbacks;

    // --- Completion / Input / Normal mode / Motion ---
    pub(crate) use crate::upcalls_features::reovim_upcall_feat_cmp_cmdline_fuzzy_complete as completion_fuzzy;
    pub(crate) use crate::upcalls_features::reovim_upcall_feat_cmp_compute_cmdrow as compute_cmdrow;
    pub(crate) use crate::upcalls_features::reovim_upcall_feat_cmp_curbuf_locked as current_buffer_locked;
    pub use crate::upcalls_features::reovim_upcall_feat_cmp_text_locked as text_locked;
    #[inline]
    pub(crate) fn locked() -> bool {
        // SAFETY: Queries global textlock/buffer-lock state on the editor main thread.
        unsafe { crate::upcalls_features::reovim_upcall_feat_cmp_text_or_buf_locked() }
    }
    #[inline]
    pub(crate) fn text_or_buffer_locked() -> bool {
        // SAFETY: Queries global textlock/curbuf lock state with a null optional `Error*` on the main thread.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_nm_check_text_or_curbuf_locked(
                ptr::null_mut(),
            )
        }
    }
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_nm_do_nv_ident as identify;
    #[inline]
    pub(crate) fn find_identifier(text: &mut *mut u8) -> usize {
        // SAFETY: `text` is a valid out-pointer for the cursor identifier slice on the editor main thread.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_nm_find_ident_under_cursor(
                (text as *mut *mut u8).cast(),
                FIND_IDENT,
                ptr::null_mut(),
            )
        }
    }
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_plain_vgetc as read_key;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_vgetc as buffer_read_key;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_nm_add_to_showcmd as show_command_key;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as list_poll;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_st_get_real_state as real_state;
    #[inline]
    pub(crate) fn cursor_down(w: reovim_base::typed_refs::LiveWindow<'_>, n: i32) {
        // SAFETY: `w` is a live `win_T` on the editor main thread.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_edit_cursor_down_inner(w.as_ptr(), n, false)
        }
    }
    #[inline]
    pub(crate) fn cursor_up(w: reovim_base::typed_refs::LiveWindow<'_>, n: i32) {
        // SAFETY: `w` is a live `win_T` on the editor main thread.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_edit_cursor_up_inner(w.as_ptr(), n, false)
        }
    }
    #[inline]
    pub(crate) fn begin_start_line() {
        // SAFETY: Moves the current window's cursor to the first non-blank on the editor main thread.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_edit_beginline(1 | 2) }
    }

    // --- Syntax, Regex, Extmark, Statusline, Command, ExEval, Runtime, Event, Search ---
    pub(crate) use crate::upcalls_l3::reovim_upcall_l3_reset_synblock as reset_syntax;
    #[inline]
    pub(crate) fn clear_buffer_syntax(buffer: reovim_base::typed_refs::LiveBuffer<'_>) {
        let syn = buffer.field_ptr(reovim_base::typed_refs::buf::SYNBLOCK);
        // SAFETY: `buffer` is a live `buf_T` on the main thread; `syn` points to its `b_s` synblock.
        unsafe {
            crate::upcalls_l3::reovim_upcall_l3_syntax_clear(syn);
        }
    }
    #[inline]
    pub(crate) fn regex_compile(pattern: &CStr) -> *mut c_void {
        // SAFETY: `pattern` is a valid NUL-terminated regex string on the editor main thread.
        unsafe {
            let magic = crate::options::reovim_magic_isset();
            crate::upcalls_l3::reovim_upcall_l3_vim_regcomp(
                pattern.as_ptr().cast_mut().cast(),
                if magic { RE_MAGIC } else { 0 },
            )
            .cast()
        }
    }
    #[inline]
    pub(crate) fn regex_execute(
        matched: &mut reovim_base::typed_refs::LiveRegMatchMut<'_>,
        name: &CStr,
    ) -> bool {
        // SAFETY: `matched` is a live writable `regmatch_T` and `name` is a NUL-terminated `CStr`.
        unsafe {
            crate::upcalls_l3::reovim_upcall_l3_vim_regexec_string(
                matched.as_ptr().cast(),
                name.as_ptr().cast_mut().cast(),
                0,
                false,
            )
        }
    }
    pub(crate) use crate::upcalls_l2::reovim_upcall_l2_extmark_free_all as free_extmarks;
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_stl_clear_click_defs as clear_click;
    #[inline]
    pub(crate) fn build_title(
        window: reovim_base::typed_refs::LiveWindow<'_>,
        output: &mut [u8],
        format: &CStr,
        icon: bool,
        width: i32,
    ) {
        // SAFETY: `window` is a live `win_T`, `output` is writable for `output.len()` bytes, and `format` is a valid CStr.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_stl_build_stl_str_hl(
                window.as_ptr(),
                output.as_mut_ptr(),
                output.len(),
                format.as_ptr().cast_mut().cast(),
                if icon {
                    K_OPT_ICONSTRING
                } else {
                    K_OPT_TITLESTRING
                },
                0,
                0,
                width,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            );
        }
    }
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as command;
    #[inline]
    pub(crate) fn buffer_trailing_error(argument: &CStr) -> *mut u8 {
        // SAFETY: `argument` is a valid NUL-terminated C string on the editor main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_ex_errmsg(
                c"E488: Trailing characters: %s".as_ptr().cast(),
                argument.as_ptr().cast_mut().cast(),
            )
        }
    }
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_enter_cleanup as cleanup_enter;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_leave_cleanup as cleanup_leave;
    #[inline]
    pub(crate) fn modeline_push(line: i32) -> i32 {
        // SAFETY: Pushes a static `"modelines"` entry onto the editor execution stack on the main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_estack_push(
                ETYPE_MODELINE,
                c"modelines".as_ptr().cast_mut().cast(),
                line,
            );
            0
        }
    }
    #[inline]
    pub(crate) fn modeline_pop(_length: i32) {
        // SAFETY: Pops the matching entry from the editor execution stack on the main thread.
        unsafe { crate::upcalls_runtime::reovim_upcall_rt_estack_pop() }
    }
    #[inline]
    pub(crate) fn exit_editor() {
        // SAFETY: Invokes editor shutdown (`getout(0)`) on the main thread.
        unsafe { crate::event::lifecycle::leave::getout(0) }
    }
    pub use crate::event::channel::reovim_channel_job_running_native as job_running;
    #[inline]
    pub(crate) fn find_path_pattern(text: &CStr, first: bool, any: bool, count: i32) {
        // SAFETY: `text` is a valid NUL-terminated C string with byte length `text.to_bytes().len()`.
        unsafe {
            crate::upcalls_l3::reovim_upcall_l3_find_pattern_in_path(
                text.as_ptr().cast_mut().cast(),
                0,
                text.to_bytes().len(),
                true,
                first,
                if any { FIND_ANY } else { FIND_DEFINE },
                count,
                ACTION_SPLIT,
                1,
                MAXLNUM,
                false,
                false,
            )
        }
    }
    #[inline]
    pub(crate) fn write_user_id() -> u64 {
        #[cfg(unix)]
        // SAFETY: `getuid` has no preconditions and cannot fail.
        unsafe {
            super::getuid() as u64
        }
        #[cfg(not(unix))]
        {
            0
        }
    }
    #[inline]
    pub(crate) fn write_group_id() -> u64 {
        #[cfg(unix)]
        // SAFETY: `getgid` has no preconditions and cannot fail.
        unsafe {
            super::getgid() as u64
        }
        #[cfg(not(unix))]
        {
            0
        }
    }

    // --- Wave 3 additions ---
    pub(crate) use crate::options::strings::reovim_free_string_option as free_string_option;
    #[inline]
    pub(crate) fn write_bytes_native(fd: i32, buf: &[u8]) -> i32 {
        // SAFETY: `buf` is a readable slice of `buf.len()` bytes.
        unsafe {
            crate::filesystem::descriptors::write_eintr(fd, buf.as_ptr().cast_mut(), buf.len())
                as i32
        }
    }
    #[inline]
    pub(crate) fn delete_buffer_diff(buffer: reovim_base::typed_refs::LiveBuffer<'_>) {
        // SAFETY: `buffer` is a live `buf_T` on the editor main thread.
        unsafe {
            crate::upcalls_l2::reovim_upcall_l2_diff_buf_delete(
                buffer.as_ptr(),
                super::need_diff_redraw.get().cast(),
                super::UPDATE_VALID,
            )
        }
    }
    #[inline]
    pub(crate) fn show_api_error_ref(e: &mut ApiError) {
        if !e.message.is_null() {
            // SAFETY: `e.message` is an owned NUL-terminated error message allocated by `xstrdup`.
            unsafe {
                crate::message::emsg(e.message);
                crate::allocation::xfree(e.message.cast());
            }
            e.message = ptr::null_mut();
        }
        e.kind = super::ERROR_NONE;
    }
    #[inline]
    pub(crate) fn write_readonly_message(cpoption: bool) -> &'static str {
        if cpoption {
            "is read-only (cannot override: \"W\" in 'cpoptions')"
        } else {
            "is read-only (add ! to override)"
        }
    }
    #[inline]
    pub(crate) fn write_error_text(kind: i32) -> &'static CStr {
        match kind {
            0 => c"Interrupted",
            1 => c"E667: Fsync failed: %s",
            2 => c"E513: Write error, conversion failed (make 'fenc' empty to override)",
            _ => c"E514: Write error (file system full?)",
        }
    }
    #[inline]
    pub(crate) fn write_event_error(kind: i32, buftype: &str) {
        match kind {
            0 => emit_fmt_msg(
                &format!("E676: No matching autocommands for buftype={buftype} buffer"),
                true,
            ),
            1 => emit_emsg(c"E203: Autocommands deleted or unloaded buffer to be written"),
            _ => emit_emsg(c"E204: Autocommand changed number of lines in unexpected way"),
        }
    }
    #[inline]
    pub(crate) fn write_patch_error(kind: i32) {
        match kind {
            0 => emit_emsg(c"E205: Patchmode: can't save original file"),
            1 => emit_emsg(c"E206: Patchmode: can't touch empty original file"),
            _ => emit_emsg(c"E207: Can't delete backup file"),
        }
    }
    #[inline]
    pub(crate) fn write_conversion_error_line(line: i32) -> String {
        format!(
            "E513: Write error, conversion failed in line {line} (make 'fenc' empty to override)"
        )
    }

    // --- Pass-2 collapsed callbacks ---
    #[inline]
    pub(crate) fn conceal_line(w: reovim_base::typed_refs::LiveWindow<'_>, line: i32) -> bool {
        // SAFETY: `w` is a live `win_T` on the editor main thread.
        unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(w.as_ptr(), line, false)
        }
    }
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_v_clear as vars_clear;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_v_unref_dict as unref_var_dict;
    #[inline]
    pub(crate) fn destroy_grid(handle: i32) {
        // SAFETY: Emits grid destroy notification for `handle` on the editor main thread.
        unsafe {
            crate::upcalls_l6_ui::reovim_upcall_l6u_c_grid_destroy(handle.into());
        }
    }
    #[inline]
    pub(crate) fn free_grid(g: reovim_base::typed_refs::LiveScreenGridMut<'_>) {
        // SAFETY: `g` is a live writable `ScreenGrid` on the editor main thread.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_free(g.as_ptr().cast());
        }
    }
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_ui_flush as popup_flush;
    #[inline]
    pub(crate) fn layout_error_ref(api_err: &mut ApiError, kind: i32) {
        let text: &'static core::ffi::CStr = match kind {
            0 => c"E1159: Cannot split a window when closing the buffer",
            1 => c"E1312: Not allowed to change the window layout in this autocmd",
            2 => c"E242: Can't split a window while closing another",
            _ => c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits",
        };
        if api_err.kind == -1 {
            api_err.kind = 0; // kErrorTypeException
            // SAFETY: `text` is a static NUL-terminated C string; `xstrdup` allocates on the main thread.
            api_err.message = unsafe { crate::allocation::xstrdup(text.as_ptr().cast()) };
        }
    }
    #[inline]
    pub(crate) fn close_current_tab() {
        // SAFETY: Closes the current tabpage on the editor main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_ex_close_tab(1);
        }
    }
    pub(crate) use crate::upcalls_l4_display::reovim_upcall_l4d_decor_clear_virttext as clear_virttext;
    #[inline]
    pub(crate) fn assign_grid(g: reovim_base::typed_refs::LiveScreenGridMut<'_>) {
        // SAFETY: `g` is a live writable `ScreenGrid` on the editor main thread.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_assign_handle(g.as_ptr().cast());
        }
    }
    #[inline]
    pub(crate) fn init_vars<Tag>(
        d: &mut Dict,
        owner: &mut reovim_base::typed_refs::LiveRefMut<'_, Tag>,
        field: reovim_base::typed_refs::FieldOffset<Tag, c_void>,
    ) {
        // SAFETY: `d` is a live `Dict` and `owner`'s `field` is its scope `dictitem_T` slot.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_init_var_dict(
                d,
                owner.field_ptr(field).cast(),
                1,
            );
        }
    }
    pub(crate) use crate::upcalls_features::reovim_upcall_feat_ex_aborting as script_aborting;
    pub(crate) use crate::upcalls_l3::reovim_upcall_l3_match_clear_matches as clear_matches;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_can_abandon as can_abandon;
    #[inline]
    pub(crate) fn dialog_changed(b: reovim_base::typed_refs::LiveBuffer<'_>) {
        // SAFETY: `b` is a live `buf_T` on the editor main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_dialog_changed(b.as_ptr(), false);
        }
    }
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_p_get_v_event as get_event;
    #[inline]
    pub(crate) fn restore_event(event: &mut Dict, s: &mut [usize; 128]) {
        // SAFETY: `event` and `s` are valid mutable references matching `get_event` on the main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_p_restore_v_event(
                event,
                s.as_mut_ptr().cast(),
            );
        }
    }
    #[inline]
    pub(crate) fn close_grid(grid: i32) {
        // SAFETY: Emits UI `win_close` event for `grid` on the editor main thread.
        unsafe {
            crate::upcalls_l6_ui::reovim_upcall_l6u_c_win_close(grid.into());
        }
    }
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_win_grid_alloc as alloc_window_grid;
    pub use crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all as status_redraw_all;
    #[inline]
    pub(crate) fn edit_filename(name: &CStr) -> i32 {
        // SAFETY: `name` is a valid NUL-terminated filename string on the editor main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_ecmd(
                0,
                name.as_ptr().cast_mut().cast(),
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                0x01,
                ptr::null_mut(),
            )
        }
    }
    pub use crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_empty as buffer_empty;
    #[inline]
    pub(crate) fn buffer_in_use_error(name: &str) {
        emit_fmt_msg(
            &format!("E937: Attempt to delete a buffer that is in use: {name}"),
            true,
        );
    }
    #[inline]
    pub(crate) fn edit_scratch(number: i32) -> i32 {
        // SAFETY: Opens scratch buffer `number` with null filename pointers on the editor main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_ecmd(
                number,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                0x01,
                ptr::null_mut(),
            )
        }
    }
    #[inline]
    pub(crate) fn clear_keymap(
        buf: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
        field: reovim_base::typed_refs::FieldOffset<reovim_base::typed_refs::BufferTag, c_void>,
    ) {
        // SAFETY: `buf` is a live writable `buf_T` whose `field` points to its keymap `garray_T`.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_dig_keymap_ga_clear(
                buf.field_ptr(field).cast(),
            );
        }
    }
    #[inline]
    pub(crate) fn free_regex<Tag>(
        owner: &mut reovim_base::typed_refs::LiveRefMut<'_, Tag>,
        field: reovim_base::typed_refs::FieldOffset<Tag, *mut c_void>,
    ) {
        let regex = owner.read(field);
        owner.write(field, ptr::null_mut());
        // SAFETY: `regex` is null or an owned `regprog_T*` read from `owner`'s `field`.
        unsafe {
            crate::upcalls_l3::reovim_upcall_l3_regex_free_program(regex.cast());
        }
    }
    #[inline]
    pub(crate) fn free_callback(
        buf: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
        field: reovim_base::typed_refs::FieldOffset<reovim_base::typed_refs::BufferTag, c_void>,
    ) {
        // SAFETY: `buf` is a live writable `buf_T` whose `field` points to an initialized `Callback`.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(buf.field_ptr(field).cast());
        }
    }
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_uc_clear as clear_user_commands;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_compl_clear_cpt as clear_complete_callbacks;
    #[inline]
    pub(crate) fn clear_buffer_mappings(
        buffer: reovim_base::typed_refs::LiveBuffer<'_>,
        abbrev: bool,
    ) {
        // SAFETY: `buffer` is a live `buf_T` on the editor main thread.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_map_clear_mode(
                buffer.as_ptr(),
                0xff,
                true,
                abbrev,
            );
        }
    }
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_ex_new_tab as new_tab_command;
    #[inline]
    pub(crate) fn get_file(number: i32, mark: i32, line: i32, force: i32) -> i32 {
        // SAFETY: Loads buffer `number` with null filename pointers on the editor main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_getfile(
                number,
                ptr::null_mut(),
                ptr::null_mut(),
                mark != 0,
                line,
                force != 0,
            )
        }
    }
    #[inline]
    pub(crate) fn adjust_cleared_marks(
        buffer: reovim_base::typed_refs::LiveBuffer<'_>,
        count: i32,
    ) {
        // SAFETY: `buffer` is a live `buf_T` on the editor main thread.
        unsafe {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_adjust_buf(
                buffer.as_ptr(),
                1,
                count,
                MAXLNUM,
                -count,
                false,
                0,
                2,
            );
        }
    }
    #[inline]
    pub(crate) fn empty_edit(force: i32, window: reovim_base::typed_refs::LiveWindow<'_>) -> i32 {
        // SAFETY: `window` is a live `win_T` on the editor main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_ecmd(
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                if force != 0 { 0x08 } else { 0 },
                window.as_ptr(),
            )
        }
    }
    pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_inindent as in_indent;
    #[inline]
    pub(crate) fn read_comparison_file(
        full: Option<&CStr>,
        shortname: Option<&CStr>,
        args: Option<reovim_base::typed_refs::LiveExarg<'_>>,
    ) -> i32 {
        let full_ptr = full.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
        let short_ptr = shortname.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
        let args_ptr = args.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveExarg::as_ptr);
        // SAFETY: `full_ptr`/`short_ptr` are null or valid NUL-terminated C strings and `args_ptr` is null or live.
        unsafe {
            crate::upcalls_l2::reovim_upcall_l2_readfile(
                full_ptr,
                short_ptr,
                0,
                0,
                MAXLNUM,
                args_ptr.cast(),
                0x01 | 0x10,
                false,
            )
        }
    }
    pub use crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck as buffer_poll;
    #[inline]
    pub(crate) fn read_open_file(
        full: Option<&CStr>,
        name: Option<&CStr>,
        args: Option<reovim_base::typed_refs::LiveExarg<'_>>,
        flags: i32,
        silent: bool,
    ) -> i32 {
        let full_ptr = full.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
        let name_ptr = name.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
        let args_ptr = args.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveExarg::as_ptr);
        // SAFETY: `full_ptr`/`name_ptr` are null or valid NUL-terminated C strings and `args_ptr` is null or live.
        unsafe {
            crate::upcalls_l2::reovim_upcall_l2_readfile(
                full_ptr,
                name_ptr,
                0,
                0,
                MAXLNUM,
                args_ptr.cast(),
                flags,
                silent,
            )
        }
    }
    pub use crate::message::reovim_message_filtered as list_message_filtered;
    pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino as buffer_parse_cino;
    pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_redrawing as title_redrawing;
    #[inline]
    pub(crate) fn sort_buffer_list(buffers: &mut [reovim_base::typed_refs::LiveBuffer<'_>]) {
        sort_descending_by_key(buffers, |item| {
            item.read(reovim_base::typed_refs::buf::LAST_USED)
        });
    }
    pub(crate) use crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match_str as completion_fuzzy_match;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_close_terminal as close_terminal_dialog;
    #[inline]
    pub(crate) fn completion_fuzzy_strings<T>(matches: &mut [T], strings: &mut *mut *mut u8) {
        // SAFETY: `matches` is a valid mutable slice of `fuzmatch_str_T` and `strings` is a valid out-slot.
        unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_fuzzymatches_to_strmatches(
                matches.as_mut_ptr().cast(),
                strings,
                matches.len() as i32,
                false,
            );
        }
    }
    #[inline]
    pub(crate) fn sort_buffer_completions(
        matches: &mut [(reovim_base::typed_refs::LiveBuffer<'_>, *mut u8)],
    ) {
        sort_descending_by_key(matches, |&(buf, _)| {
            buf.read(reovim_base::typed_refs::buf::LAST_USED)
        });
    }
    #[inline]
    pub(crate) fn copy_file_xattr(name: &CStr, backup: &CStr) {
        #[cfg(target_os = "linux")]
        // SAFETY: `name` and `backup` are valid NUL-terminated C path strings.
        unsafe {
            crate::filesystem::attributes::os_copy_xattr(
                name.as_ptr().cast_mut().cast(),
                backup.as_ptr().cast_mut().cast(),
            );
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (name, backup);
        }
    }
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure as write_check_secure;
    #[inline]
    pub(crate) fn write_skip_file(
        list: &CStr,
        sfname: Option<&CStr>,
        ffname: Option<&CStr>,
    ) -> bool {
        let mut buf = [0u8; 4096];
        let sfname_ptr = sfname.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
        let ffname_ptr = ffname.map_or(ptr::null_mut(), |f| f.as_ptr().cast_mut().cast());
        // SAFETY: `list` is NUL-terminated, `sfname_ptr`/`ffname_ptr` are null or NUL-terminated, and `buf` is a 4096-byte scratch buffer.
        unsafe {
            crate::upcalls_l2::reovim_upcall_l2_match_file_pat_list(
                list.as_ptr().cast_mut().cast(),
                sfname_ptr,
                ffname_ptr,
                buf.as_mut_ptr(),
                buf.len(),
            )
        }
    }
    pub(crate) use crate::filesystem::operations::os_fsync as write_fsync;
    #[inline]
    pub(crate) fn write_character_convert(encoding: &CStr, temp: &CStr, name: &CStr) -> i32 {
        // SAFETY: `encoding`, `temp`, and `name` are valid NUL-terminated C strings on the editor main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_charconvert(
                c"utf-8".as_ptr().cast(),
                encoding.as_ptr().cast_mut().cast(),
                temp.as_ptr().cast_mut().cast(),
                name.as_ptr().cast_mut().cast(),
            )
        }
    }
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_should_abort as write_should_abort;
    #[inline]
    pub(crate) fn split_clear_message() {
        // SAFETY: Clears the command-line message row using live editor globals on the main thread.
        unsafe {
            let rows = *super::host::rows();
            *crate::message::host::message_row() = rows - 1;
            reovim_base::editor_globals::set_msg_col(reovim_base::editor_globals::sc_col());
            crate::message::reovim_msg_clr_eos_force();
            crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col();
            *crate::message::host::message_row() = rows - 1;
            reovim_base::editor_globals::set_msg_col(0);
        }
    }
    #[inline]
    pub(crate) const fn default_fmark_value() -> crate::value::abi_types::Mark {
        crate::value::abi_types::Mark {
            position: crate::value::mbyte::Position {
                line: 1,
                col: 0,
                extra: 0,
            },
            number: 0,
            timestamp: 0,
            view: crate::value::abi_types::MarkView {
                top_offset: 0,
                skipcol: 0,
            },
            additional: ptr::null_mut(),
        }
    }
    #[inline]
    pub(crate) const fn zero_fmark_value() -> crate::value::abi_types::Mark {
        crate::value::abi_types::Mark {
            position: crate::value::mbyte::Position {
                line: 0,
                col: 0,
                extra: 0,
            },
            number: 0,
            timestamp: 0,
            view: crate::value::abi_types::MarkView {
                top_offset: 0,
                skipcol: 0,
            },
            additional: ptr::null_mut(),
        }
    }
    #[inline]
    pub(crate) fn default_fmark() -> *mut c_void {
        std::thread_local! {
            static DEFAULT_FMARK: core::cell::UnsafeCell<crate::value::abi_types::Mark> =
                const { core::cell::UnsafeCell::new(default_fmark_value()) };
        }
        DEFAULT_FMARK.with(|mark| mark.get().cast())
    }
    #[inline]
    pub(crate) fn emit_write_error(
        kind: i32,
        num: &str,
        message: &str,
        io_buf: &str,
        err_msg: &str,
    ) {
        match kind {
            0 => emit_fmt_msg(&format!("{num}: {io_buf}{message}: {err_msg}"), true),
            1 => emit_fmt_msg(&format!("{num}: {io_buf}{message}"), true),
            2 => {
                let formatted = message.replacen("%s", err_msg, 1);
                emit_fmt_msg(&formatted, true);
            }
            _ => emit_fmt_msg(message, true),
        }
    }
    #[inline]
    pub(crate) fn mkdir_backup_error(failed: &str, err_msg: &str) {
        emit_fmt_msg(
            &format!("E303: Unable to create directory \"{failed}\" for backup file: {err_msg}"),
            true,
        );
    }
    #[inline]
    pub(crate) fn buffer_is_fifo(name: Option<&CStr>) -> bool {
        #[cfg(unix)]
        {
            let name_ptr = name.map_or(ptr::null_mut(), |n| n.as_ptr().cast_mut().cast());
            // SAFETY: `name_ptr` is null or a valid NUL-terminated C path string.
            let perm = unsafe { crate::filesystem::os_getperm(name_ptr) };
            classify_fifo_perm(perm, name.map(CStr::to_bytes))
        }
        #[cfg(not(unix))]
        {
            let _ = name;
            false
        }
    }
    #[inline]
    pub(crate) fn buffer_number_overflow() {
        // SAFETY: Called on the main thread to emit the overflow warning message.
        unsafe {
            crate::message::emsg(c"W14: Warning: List of file names overflow".as_ptr().cast());
            if *crate::message::host::error_silent() == 0 && !*crate::message::host::assert_fails()
            {
                crate::message::reovim_msg_delay(3001, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{classify_fifo_perm, copy_cstr_into, sort_descending_by_key};

    #[test]
    fn copy_cstr_into_truncates_and_nul_terminates_safely() {
        let mut empty = [];
        assert_eq!(copy_cstr_into(&mut empty, b"abc"), 0);

        let mut tiny = [0xAAu8; 1];
        assert_eq!(copy_cstr_into(&mut tiny, b"abc"), 0);
        assert_eq!(tiny, [0]);

        let mut buf = [0xAAu8; 5];
        assert_eq!(copy_cstr_into(&mut buf, b"abcdef"), 4);
        assert_eq!(&buf, b"abcd\0");

        let mut exact = [0xAAu8; 4];
        assert_eq!(copy_cstr_into(&mut exact, b"hi"), 2);
        assert_eq!(&exact[..3], b"hi\0");
    }

    #[test]
    fn sort_descending_by_key_is_stable() {
        let mut items = [("a", 10), ("b", 30), ("c", 20), ("d", 30), ("e", 10)];
        sort_descending_by_key(&mut items, |&(_, k)| k);
        assert_eq!(
            items,
            [("b", 30), ("d", 30), ("c", 20), ("a", 10), ("e", 10)]
        );
    }

    #[test]
    fn classify_fifo_perm_handles_fifo_socket_and_dev_fd() {
        assert!(!classify_fifo_perm(-1, None));
        assert!(classify_fifo_perm(0o010644, None));
        assert!(classify_fifo_perm(0o140755, None));
        assert!(!classify_fifo_perm(0o100644, Some(b"/dev/fd/3")));
        assert!(!classify_fifo_perm(0o020666, Some(b"/dev/fd/0")));
        assert!(!classify_fifo_perm(0o020666, Some(b"/dev/fd/2")));
        assert!(classify_fifo_perm(0o020666, Some(b"/dev/fd/3")));
        assert!(classify_fifo_perm(0o020666, Some(b"/dev/fd/12")));
        assert!(!classify_fifo_perm(0o020666, Some(b"/dev/null")));
    }

    #[test]
    fn direct_text_formatters_cover_all_variants() {
        use super::{fileinfo_lines_text, format_arguments_text, format_relative_position_text};
        assert_eq!(format_relative_position_text(0, 50), "All");
        assert_eq!(format_relative_position_text(1, 50), "Bot");
        assert_eq!(format_relative_position_text(2, 50), "Top");
        assert_eq!(format_relative_position_text(3, 5), " 5%");
        assert_eq!(format_relative_position_text(3, 42), "42%");

        assert_eq!(format_arguments_text(false, 2, 5), " (2 of 5)");
        assert_eq!(format_arguments_text(true, 2, 5), " ((2) of 5)");

        assert_eq!(fileinfo_lines_text(1, 1, 100, true), "1 line --100%--");
        assert_eq!(fileinfo_lines_text(1, 10, 50, true), "10 lines --50%--");
        assert_eq!(
            fileinfo_lines_text(3, 10, 30, false),
            "line 3 of 10 --30%-- col "
        );
    }
}
