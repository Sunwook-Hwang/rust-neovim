//! Direct Rust implementations of collapsed `WindowHost` callbacks.
use super::*;
use crate::runtime_rs::uv::error::UvError;
use core::ffi::c_void;
use reovim_base::SyncCell;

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
unsafe fn cstr_copy(dst: *mut u8, cap: usize, src: &[u8]) -> usize {
    if cap == 0 {
        return 0;
    }
    // SAFETY: Caller provides writable `dst` of at least `cap` bytes.
    let out = unsafe { core::slice::from_raw_parts_mut(dst, cap) };
    copy_cstr_into(out, src)
}

#[inline]
unsafe fn emit_fmt_msg(msg: &str, is_err: bool) {
    let bytes = msg.as_bytes();
    let mut stack = [0u8; 512];
    if bytes.len() < stack.len() {
        stack[..bytes.len()].copy_from_slice(bytes);
        stack[bytes.len()] = 0;
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            if is_err {
                crate::message::emsg(stack.as_ptr());
            } else {
                crate::message::reovim_msg(stack.as_ptr(), 0);
            }
        }
    } else {
        let mut owned = Vec::with_capacity(bytes.len() + 1);
        owned.extend_from_slice(bytes);
        owned.push(0);
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            if is_err {
                crate::message::emsg(owned.as_ptr());
            } else {
                crate::message::reovim_msg(owned.as_ptr(), 0);
            }
        }
    }
}

pub mod host_fns {
    use super::*;
    // --- Window-internal circular callbacks ---
    #[inline]
    pub(crate) unsafe fn buffer_type(b: *mut c_void, terminal: bool) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_type(
                b,
                if terminal { 3 } else { 2 },
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn prompt(b: *mut c_void) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_type(b, 4) }
    }
    pub(crate) use super::frame::reovim_buf_hide as buffer_hide;
    pub(crate) use super::frame::reovim_do_autochdir as autochdir;
    #[inline]
    pub(crate) unsafe fn new_buffer() -> *mut c_void {
        // SAFETY: Called on the main thread to allocate a listed empty buffer.
        unsafe {
            super::frame::reovim_buflist_new(
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                super::LISTED_BUFFER_CREATION_FLAG,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn goto_buffer(number: i32) {
        // SAFETY: Called on the main thread to switch to buffer `number`.
        unsafe {
            super::frame::reovim_do_buffer_ext(
                super::GOTO_BUFFER_ACTION,
                super::BUFFER_FIRST_START,
                super::BUFFER_FORWARD,
                number,
                0,
            );
        }
    }
    pub(crate) use super::frame::reovim_buflist_findnr as find_buffer;
    #[inline]
    pub(crate) unsafe fn edit_alternate(number: i32) {
        // SAFETY: Called on the main thread to edit alternate buffer `number`.
        unsafe {
            super::frame::reovim_buflist_getfile(number, 0, super::GETFILE_ALT, 0);
        }
    }
    #[inline]
    pub(crate) unsafe fn find_filename_buffer(name: *const u8) -> *mut c_void {
        // SAFETY: Caller passes a valid NUL-terminated filename string.
        unsafe { super::frame::reovim_buflist_findname_exp(name.cast_mut()) }
    }
    pub(crate) use super::frame::reovim_window_sort_floats as sort_floats;
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_init_tick as init_changedtick;
    pub(crate) use crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_reset_title as reset_title;

    // --- Pure Rust / Filesystem / Paths / SHA256 / Environment / Time / Allocation ---
    pub(crate) use crate::filesystem::operations::reovim_os_dirname as dirname;
    #[inline]
    pub(crate) unsafe fn chdir(path: *const u8) -> i32 {
        // SAFETY: Caller passes a valid NUL-terminated directory path.
        unsafe { crate::filesystem::executable::reovim_os_chdir(path, 0) }
    }
    #[inline]
    pub(crate) unsafe fn file_id(name: *mut u8, id: *mut c_void) -> bool {
        // SAFETY: Caller passes valid NUL-terminated `name` and writable `FileId` storage.
        unsafe { crate::filesystem::reovim_os_fileid(name, id.cast()) }
    }
    pub(crate) use crate::paths::native::fnamecmp as compare_filename;
    #[inline]
    pub(crate) unsafe fn full_name(name: *mut u8) -> *mut u8 {
        // SAFETY: Caller passes a valid NUL-terminated filename string.
        unsafe { crate::paths::full_name_save(name, cfg!(unix)) }
    }
    #[inline]
    pub(crate) unsafe fn slash_adjust(name: *mut u8) {
        #[cfg(windows)]
        // SAFETY: Caller passes a writable NUL-terminated filename buffer.
        unsafe {
            crate::paths::native::slash_adjust(name);
        }
        #[cfg(not(windows))]
        {
            let _ = name;
        }
    }
    #[inline]
    pub(crate) unsafe fn after_path_separator(start: *mut u8, end: *mut u8) -> bool {
        // SAFETY: Caller guarantees `start` and `end` point within the same path buffer.
        unsafe { crate::paths::after_pathsep(start, end) }
    }
    pub(crate) use crate::paths::path_tail as title_path_tail;
    #[inline]
    pub(crate) unsafe fn buffer_home_replace(
        buffer: *mut c_void,
        name: *mut u8,
        output: *mut u8,
        size: usize,
    ) {
        // SAFETY: Caller passes a valid buffer pointer (or null) and writable `output` of `size` bytes.
        unsafe {
            crate::environment::home::home_replace_c(buffer.cast_const(), name, output, size, true);
        }
    }
    pub(crate) use crate::filesystem::executable::reovim_os_nodetype as node_type;
    #[inline]
    pub(crate) unsafe fn get_permissions(path: *const u8) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::reovim_os_getperm(path) }
    }
    #[inline]
    pub(crate) unsafe fn is_directory(path: *const u8) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::reovim_os_isdir(path) }
    }
    #[inline]
    pub(crate) unsafe fn file_info(name: *mut u8, info: *mut c_void) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::reovim_os_fileinfo(name, info.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn file_hardlinks(info: *mut c_void) -> u64 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::reovim_os_fileinfo_hardlinks(info.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn file_info_link(name: *mut u8, info: *mut c_void) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::reovim_os_fileinfo_link(name, info.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn file_info_same(first: *mut c_void, second: *mut c_void) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::reovim_os_fileinfo_id_equal(first.cast(), second.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn open_file(name: *mut u8, flags: i32, mode: i32) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::descriptors::reovim_os_open(name, flags, mode) }
    }
    #[inline]
    pub(crate) unsafe fn close_file(fd: i32) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::descriptors::reovim_os_close(fd) }
    }
    #[inline]
    pub(crate) unsafe fn write_close_descriptor(fd: i32) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::descriptors::reovim_os_close(fd) }
    }
    #[inline]
    pub(crate) unsafe fn remove_file(name: *mut u8) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::operations::reovim_os_remove(name) }
    }
    #[inline]
    pub(crate) unsafe fn file_exists(name: *mut u8) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::reovim_os_path_exists(name) }
    }
    #[inline]
    pub(crate) unsafe fn copy_file(name: *mut u8, backup: *mut u8) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::filesystem::operations::reovim_os_copy(name, backup, UV_FS_COPYFILE_FICLONE)
        }
    }
    #[inline]
    pub(crate) unsafe fn set_permissions(name: *mut u8, mode: i32) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::operations::reovim_os_setperm(name, mode) }
    }
    #[inline]
    pub(crate) unsafe fn set_file_owner(name: *mut u8, owner: u64, group: u64) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::operations::reovim_os_chown(name, owner as _, group as _) }
    }
    #[inline]
    pub(crate) unsafe fn set_descriptor_owner(fd: i32, owner: u64, group: u64) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::operations::reovim_os_fchown(fd, owner as _, group as _) }
    }
    #[inline]
    pub(crate) unsafe fn set_file_times(name: *mut u8, access: f64, modified: f64) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::operations::reovim_os_file_settime(name, access, modified) }
    }
    #[inline]
    pub(crate) unsafe fn set_file_acl(name: *mut u8, acl: *mut c_void) {
        crate::filesystem::attributes::reovim_os_set_acl(name, acl)
    }
    #[inline]
    pub(crate) unsafe fn write_get_acl(name: *mut u8) -> *mut c_void {
        crate::filesystem::attributes::reovim_os_get_acl(name)
    }
    #[inline]
    pub(crate) unsafe fn write_free_acl(acl: *mut c_void) {
        crate::filesystem::attributes::reovim_os_free_acl(acl)
    }
    #[inline]
    pub(crate) unsafe fn file_is_writable(name: *mut u8) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::reovim_os_file_is_writable(name) != 0 }
    }
    #[inline]
    pub(crate) unsafe fn mkdir_backup(path: *mut u8, failed: *mut *mut u8) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::filesystem::operations::reovim_os_mkdir_recurse(
                path,
                0o755,
                failed,
                ptr::null_mut(),
                b'/',
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_hash_start(context: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::codec::sha256::reovim_sha256_start(context.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn write_hash_update(context: *mut c_void, bytes: *mut u8, len: usize) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::codec::sha256::reovim_sha256_update(context.cast(), bytes, len) }
    }
    #[inline]
    pub(crate) unsafe fn write_hash_finish(context: *mut c_void, hash: *mut u8) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::codec::sha256::reovim_sha256_finish(context.cast(), hash) }
    }
    #[inline]
    pub(crate) unsafe fn write_try_malloc(size: usize) -> *mut u8 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::allocation::reovim_verbose_try_malloc(size).cast() }
    }
    #[inline]
    pub(crate) unsafe fn vim_version() -> i32 {
        // SAFETY: pure constant version query via L4 link-time upcall.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_min_vim_version() }
    }
    #[inline]
    pub(crate) unsafe fn list_text_width(text: *mut u8) -> i32 {
        unsafe { crate::text::vim_strsize(text) }
    }
    #[inline]
    pub(crate) unsafe fn digits_int(s: *mut *const u8) -> i32 {
        // SAFETY: link-time L4 eval text upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_getdigits_int(s.cast(), true, 0) }
    }
    #[inline]
    pub(crate) unsafe fn no_name() -> *mut u8 {
        c"[No Name]".as_ptr().cast_mut().cast()
    }
    #[inline]
    pub(crate) unsafe fn buffer_label(label: i32) -> *mut u8 {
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
    pub(crate) unsafe fn write_error_message(kind: i32) -> *mut u8 {
        let s = if kind == 0 {
            c"is not a file or writable device"
        } else {
            c"is a directory"
        };
        s.as_ptr().cast_mut().cast()
    }
    #[inline]
    pub(crate) unsafe fn format_relative_position(
        out: *mut u8,
        size: usize,
        kind: i32,
        percentage: i32,
    ) -> i32 {
        let text = match kind {
            0 => "All".to_string(),
            1 => "Bot".to_string(),
            2 => "Top".to_string(),
            _ => format!("{:>3}", format!("{percentage}%")),
        };
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { cstr_copy(out, size, text.as_bytes()) as i32 }
    }
    #[inline]
    pub(crate) unsafe fn format_arguments(
        out: *mut u8,
        size: usize,
        invalid: bool,
        position: i32,
        count: i32,
    ) -> i32 {
        let text = if invalid {
            format!(" (({position}) of {count})")
        } else {
            format!(" ({position} of {count})")
        };
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { cstr_copy(out, size, text.as_bytes()) as i32 }
    }
    #[inline]
    pub(crate) unsafe fn fileinfo_lines(
        output: *mut u8,
        size: usize,
        current: i64,
        count: i64,
        percent: i32,
        ruler: bool,
    ) -> usize {
        let text = if ruler {
            if count == 1 {
                format!("{count} line --{percent}%--")
            } else {
                format!("{count} lines --{percent}%--")
            }
        } else {
            format!("line {current} of {count} --{percent}%-- col ")
        };
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { cstr_copy(output, size, text.as_bytes()) }
    }
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn list_format_entry(
        text: *mut u8,
        size: usize,
        number: i32,
        listed: i32,
        selected: i32,
        active: i32,
        readonly: i32,
        changed: i32,
        name: *mut u8,
    ) -> usize {
        let name_str = if name.is_null() {
            ""
        } else {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { CStr::from_ptr(name.cast()) }
                .to_str()
                .unwrap_or("")
        };
        let formatted = format!(
            "{number:3}{}{}{}{}{} \"{name_str}\"",
            listed as u8 as char,
            selected as u8 as char,
            active as u8 as char,
            readonly as u8 as char,
            changed as u8 as char,
        );
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { cstr_copy(text, size, formatted.as_bytes()) }
    }
    #[inline]
    pub(crate) unsafe fn list_format_line(text: *mut u8, size: usize, line: i64) {
        let formatted = format!("line {line}");
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            cstr_copy(text, size, formatted.as_bytes());
        }
    }
    #[inline]
    pub(crate) unsafe fn write_message_conversion_line(line: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        let existing = unsafe { CStr::from_ptr(super::IO_BUFFER.cast()) }
            .to_bytes()
            .len();
        let added = format!(" in line {line};");
        if existing < 1024 {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe {
                cstr_copy(
                    super::IO_BUFFER.add(existing),
                    1024 - existing,
                    added.as_bytes(),
                );
            }
        }
    }

    // --- Messages & Errors ---
    #[inline]
    pub(crate) unsafe fn error(kind: i32, text: *const u8) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            match kind {
                0 => {
                    let s = if text.is_null() {
                        ""
                    } else {
                        CStr::from_ptr(text.cast()).to_str().unwrap_or("")
                    };
                    emit_fmt_msg(&format!("E15: Invalid expression: \"{s}\""), true);
                }
                1 => {
                    crate::message::emsg(
                        c"E1308: Cannot resize a window in another tab page"
                            .as_ptr()
                            .cast(),
                    );
                }
                2 => {
                    crate::message::emsg(c"E957: Invalid window number".as_ptr().cast());
                }
                3 => {
                    crate::message::emsg(
                        c"E855: Autocommands caused command to abort"
                            .as_ptr()
                            .cast(),
                    );
                }
                4 => {
                    crate::message::emsg(
                        c"E1513: Cannot switch buffer. 'winfixbuf' is enabled"
                            .as_ptr()
                            .cast(),
                    );
                }
                _ => {
                    crate::message::emsg(c"E36: Not enough room".as_ptr().cast());
                }
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_keep_msg() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::message::reovim_set_keep_msg(ptr::null(), 0) }
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_error() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::message::emsg(
                c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits"
                    .as_ptr()
                    .cast(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn message_flush() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::message::reovim_msg_ui_flush() }
    }
    #[inline]
    pub(crate) unsafe fn move_error(kind: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            match kind {
                0 => {
                    crate::message::emsg(c"E5602: Cannot exchange or rotate float".as_ptr().cast());
                }
                1 => {
                    crate::message::emsg(
                        c"E443: Cannot rotate when another window is split"
                            .as_ptr()
                            .cast(),
                    );
                }
                2 => {
                    crate::message::reovim_iemsg(
                        c"INTERNAL: trying to move a window into another frame"
                            .as_ptr()
                            .cast(),
                    );
                }
                _ => {
                    crate::message::emsg(
                        c"E442: Can't split topleft and botright at the same time"
                            .as_ptr()
                            .cast(),
                    );
                }
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn close_others_message(kind: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            match kind {
                0 => {
                    crate::message::emsg(
                        c"E5601: Cannot close window, only floating window would remain"
                            .as_ptr()
                            .cast(),
                    );
                }
                1 => {
                    crate::message::reovim_msg(c"Already only one window".as_ptr().cast(), 0);
                }
                _ => {
                    crate::message::emsg(c"E445: Other window contains changes".as_ptr().cast());
                }
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn close_error(kind: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            match kind {
                0 => {
                    crate::message::emsg(c"E444: Cannot close last window".as_ptr().cast());
                }
                1 => {
                    crate::message::emsg(c"E813: Cannot close autocmd window".as_ptr().cast());
                }
                2 => {
                    crate::message::emsg(
                        c"E814: Cannot close window, only autocmd window would remain"
                            .as_ptr()
                            .cast(),
                    );
                }
                3 => {
                    crate::message::emsg(
                        c"E5601: Cannot close window, only floating window would remain"
                            .as_ptr()
                            .cast(),
                    );
                }
                _ => {
                    crate::message::reovim_internal_error(c"win_close_othertab()".as_ptr().cast());
                }
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn window_command_error(kind: i32, number: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            match kind {
                0 => {
                    crate::message::emsg(c"E23: No alternate file".as_ptr().cast());
                }
                1 => {
                    emit_fmt_msg(&format!("E92: Buffer {number} not found"), true);
                }
                _ => {
                    crate::message::emsg(c"E441: There is no preview window".as_ptr().cast());
                }
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_write_error() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::message::emsg(
                c"E382: Cannot write, 'buftype' option is set"
                    .as_ptr()
                    .cast(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn modified_buffer_error(running: bool, number: Option<i32>) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            if running {
                crate::message::emsg(
                    c"E948: Job still running (add ! to end the job)"
                        .as_ptr()
                        .cast(),
                );
            } else if let Some(number) = number {
                emit_fmt_msg(
                    &format!(
                        "E89: No write since last change for buffer {number} (add ! to override)"
                    ),
                    true,
                );
            } else {
                crate::message::emsg(
                    c"E37: No write since last change (add ! to override)"
                        .as_ptr()
                        .cast(),
                );
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn write_changed_warning() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::message::reovim_msg(
                c"WARNING: The file has been changed since reading it!!!"
                    .as_ptr()
                    .cast(),
                HLF_E,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn pattern_error(match_kind: i32, pattern: *const u8) {
        let p = if pattern.is_null() {
            ""
        } else {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { CStr::from_ptr(pattern.cast()) }
                .to_str()
                .unwrap_or("")
        };
        let msg = if match_kind == -2 {
            format!("E93: More than one match for {p}")
        } else {
            format!("E94: No matching buffer for {p}")
        };
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { emit_fmt_msg(&msg, true) };
    }
    #[inline]
    pub(crate) unsafe fn empty_buffer_error() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::message::emsg(c"E90: Cannot unload last buffer".as_ptr().cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn duplicate_buffer_name_error() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::message::emsg(c"E95: Buffer with this name already exists".as_ptr().cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_delete_error(action: i32) {
        let msg: &[u8] = if action == super::UNLOAD_BUFFER_ACTION {
            b"E515: No buffers were unloaded"
        } else if action == super::DELETE_BUFFER_ACTION {
            b"E516: No buffers were deleted"
        } else {
            b"E517: No buffers were wiped out"
        };
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            cstr_copy(super::IO_BUFFER, 1024, msg);
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_delete_report(action: i32, count: i32) {
        let verb = if action == super::UNLOAD_BUFFER_ACTION {
            "unloaded"
        } else if action == super::DELETE_BUFFER_ACTION {
            "deleted"
        } else {
            "wiped out"
        };
        let noun = if count == 1 { "buffer" } else { "buffers" };
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { emit_fmt_msg(&format!("{count} {noun} {verb}"), false) };
    }
    #[inline]
    pub(crate) unsafe fn buffer_autocommand_abort() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::message::emsg(
                c"E855: Autocommands caused command to abort"
                    .as_ptr()
                    .cast(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn fileinfo_message(text: *mut u8) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::message::reovim_msg(text, 0);
        }
    }
    #[inline]
    pub(crate) unsafe fn fileinfo_truncate(text: *mut u8) -> *mut u8 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::message::reovim_msg_trunc(text, false, 0) }
    }
    #[inline]
    pub(crate) unsafe fn fileinfo_keep_message(text: *mut u8) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::message::reovim_set_keep_msg(text, 0) }
    }
    #[inline]
    pub(crate) unsafe fn list_message_kind() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast()) }
    }
    #[inline]
    pub(crate) unsafe fn list_message_newline() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::message::msg_putchar(b'\n' as i32) }
    }
    #[inline]
    pub(crate) unsafe fn list_message_output(text: *mut u8) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::message::reovim_msg_outtrans(text, 0, false);
        }
    }
    #[inline]
    pub(crate) unsafe fn switch_buffer_error(kind: i32, count: i32, buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            match kind {
                0 => {
                    crate::message::emsg(c"E84: No modified buffer found".as_ptr().cast());
                }
                1 => {
                    crate::message::emsg(c"E85: There is no listed buffer".as_ptr().cast());
                }
                2 => {
                    emit_fmt_msg(&format!("E86: Buffer {count} does not exist"), true);
                }
                3 => {
                    crate::message::emsg(c"E87: Cannot go beyond last buffer".as_ptr().cast());
                }
                4 => {
                    crate::message::emsg(c"E88: Cannot go before first buffer".as_ptr().cast());
                }
                5 => {
                    let fnum = load::<i32>(buffer, crate::value::window::BUF_NUMBER);
                    emit_fmt_msg(
                        &format!(
                            "E89: No write since last change for buffer {fnum} (add ! to override)"
                        ),
                        true,
                    );
                }
                6 => {
                    let fname = load::<*const u8>(buffer, crate::value::window::BUF_FNAME);
                    let s = if fname.is_null() {
                        ""
                    } else {
                        CStr::from_ptr(fname.cast()).to_str().unwrap_or("")
                    };
                    emit_fmt_msg(
                        &format!("E89: {s} will be killed (add ! to override)"),
                        true,
                    );
                }
                7 => {
                    crate::message::emsg(
                        c"E1546: Cannot switch to a closing buffer".as_ptr().cast(),
                    );
                }
                _ => {}
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn write_initial_error(longname: bool) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            if longname {
                crate::message::emsg(c"E75: Name too long".as_ptr().cast());
            } else {
                crate::message::emsg(c"E749: Empty buffer".as_ptr().cast());
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn write_interrupt_message() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::message::reovim_msg(c"Interrupted".as_ptr().cast(), 0);
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        }
    }
    #[inline]
    pub(crate) unsafe fn write_message_success() -> *mut u8 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
    pub(crate) unsafe fn write_damage_warning() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
    pub(crate) unsafe fn confirm_changed_write() -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_prompt_ask_yesno(
                c"Do you really want to write to it".as_ptr().cast(),
            )
        }
    }

    // --- Autocmds ---
    #[inline]
    pub(crate) unsafe fn autocmd(event: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::autocmd::apply_autocmds(
                event,
                ptr::null(),
                ptr::null(),
                false,
                *super::host::current_buf(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn autocmd_null(event: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::autocmd::apply_autocmds(event, ptr::null(), ptr::null(), false, ptr::null_mut());
        }
    }
    #[inline]
    pub(crate) unsafe fn autocmd_named(event: i32, name: *const u8, b: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::autocmd::apply_autocmds(event, name, name, false, b);
        }
    }
    #[inline]
    pub(crate) unsafe fn stdin_post(status: *mut i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
    pub(crate) unsafe fn buffer_event_retval(event: i32, buffer: *mut c_void, status: *mut i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply_retval(
                event,
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                buffer,
                status,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn write_event(
        event: i32,
        name: *mut u8,
        io: *mut u8,
        buffer: *mut c_void,
        args: *mut c_void,
    ) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply_exarg(
                event, name, io, false, buffer, args,
            )
        }
    }

    // --- UI / Screen / Compositor / Grid ---
    #[inline]
    pub(crate) unsafe fn ui_tabline() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_has(K_UI_TABLINE) }
    }
    #[inline]
    pub(crate) unsafe fn multigrid() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_has(K_UI_MULTIGRID) }
    }
    #[inline]
    pub(crate) unsafe fn check_cursor_grid(grid: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_check_cursor_grid(grid) }
    }
    #[inline]
    pub(crate) unsafe fn redraw(w: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            if !w.is_null() {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
                    w,
                    crate::value::window::UPDATE_INVALID,
                );
            } else {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(
                    crate::value::window::UPDATE_INVALID,
                );
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn comp_col() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col() }
    }
    #[inline]
    pub(crate) unsafe fn showmode() -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_showmode() }
    }
    #[inline]
    pub(crate) unsafe fn must_redraw(kind: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_set_must_redraw(kind) }
    }
    #[inline]
    pub(crate) unsafe fn remove_grid(grid: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_remove_grid(grid.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn adjust_layers(index: usize, raise: bool) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_layers_adjust(index, raise) }
    }
    #[inline]
    pub(crate) unsafe fn put_grid(
        g: *mut c_void,
        row: i32,
        col: i32,
        height: i32,
        width: i32,
        valid: bool,
    ) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_put_grid(
                g.cast(),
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
    pub(crate) unsafe fn adjust_grid(g: *mut c_void, r: *mut i32, c: *mut i32) -> *mut c_void {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_grid_adjust(g.cast(), r, c).cast() }
    }

    // --- Options ---
    #[inline]
    pub(crate) unsafe fn set_ch(n: i64) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
    pub(crate) unsafe fn preview_buffer_wipe(b: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
                b,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn scratch_options() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
    #[inline]
    pub(crate) unsafe fn scrolloff(w: *mut c_void) -> i64 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::reovim_get_scrolloff_value(w) }
    }
    #[inline]
    pub(crate) unsafe fn clear_options(o: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::reovim_clear_winopt(o) }
    }
    #[inline]
    pub(crate) unsafe fn copy_options_raw(source: *mut c_void, target: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::reovim_copy_winopt(source, target) }
    }
    #[inline]
    pub(crate) unsafe fn copy_win_options(old: *mut c_void, new: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::lifecycle::reovim_win_copy_options(old, new) }
    }
    #[inline]
    pub(crate) unsafe fn window_was_set() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::lifecycle::reovim_option_was_set(K_OPT_WINDOW) }
    }
    #[inline]
    pub(crate) unsafe fn write_get_backup_options(buffer: *mut c_void) -> u32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::lifecycle::reovim_get_bkc_flags(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn copy_buffer_options(b: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::reovim_buf_copy_options(b, BCO_ENTER | BCO_NOHELP) }
    }
    #[inline]
    pub(crate) unsafe fn copy_buffer_options_flags(b: *mut c_void, flags: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::reovim_buf_copy_options(b, flags) }
    }
    #[inline]
    pub(crate) unsafe fn fileinfo_silent() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::reovim_shortmess(SHM_FILEINFO) }
    }
    #[inline]
    pub(crate) unsafe fn shortmessage_modified() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::reovim_shortmess(SHM_MOD) }
    }
    #[inline]
    pub(crate) unsafe fn shortmessage_readonly() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::reovim_shortmess(SHM_RO) }
    }
    #[inline]
    pub(crate) unsafe fn write_shortmessage(flag: i32) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::reovim_shortmess(flag) }
    }
    #[inline]
    pub(crate) unsafe fn modeline_do_set(arg: *mut u8, flags: i32) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::reovim_do_set(arg, flags) }
    }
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
    #[inline]
    pub(crate) unsafe fn write_file_format(buffer: *mut c_void, args: *mut c_void) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::reovim_get_fileformat_force(buffer, args) }
    }
    #[inline]
    pub(crate) unsafe fn parse_highlights(w: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::options::reovim_parse_winhl_opt(ptr::null(), w);
        }
    }

    // --- Marks (via self.marks_host — ZERO extern statics!) ---
    #[inline]
    pub(crate) unsafe fn set_jumpmark() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setmark(b'\'' as i32);
        }
    }
    #[inline]
    pub(crate) unsafe fn copy_jumps(old: *mut c_void, new: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_m_copy_jumplist(old, new) }
    }
    #[inline]
    pub(crate) unsafe fn free_jumps(w: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_m_free_jumplist(w) }
    }
    #[inline]
    pub(crate) unsafe fn restore_mark_view(m: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_m_view_restore(m.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn check_mark_names(b: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_m_fmarks_check_names(b) }
    }
    #[inline]
    pub(crate) unsafe fn clear_buffer_mark(m: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_m_clear_fmark(m.cast(), 0) }
    }
    #[inline]
    pub(crate) unsafe fn clear_all_buffer_marks(b: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_m_clrallmarks(b, 0) }
    }
    #[inline]
    pub(crate) unsafe fn buffer_set_last_cursor(w: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_m_set_last_cursor(w) }
    }

    // --- Diff ---
    #[inline]
    pub(crate) unsafe fn buffer_diffmode(buffer: *mut c_void) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2::reovim_upcall_l2_diff_mode_buf(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn add_buffer_diff(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l2::reovim_upcall_l2_diff_buf_add(buffer);
        }
    }

    // --- Fold ---
    #[inline]
    pub(crate) unsafe fn deepest_nesting(w: *mut c_void) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2::reovim_upcall_l2_fold_deepest_window(w) }
    }
    #[inline]
    pub(crate) unsafe fn delete_folds(b: *mut c_void, folds: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2::reovim_upcall_l2_fold_delete_tree(b, folds.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn copy_folding(old: *mut c_void, new: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2::reovim_upcall_l2_fold_copy_state(old, new) }
    }
    #[inline]
    pub(crate) unsafe fn init_folds(w: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2::reovim_upcall_l2_fold_init(w) }
    }
    #[inline]
    pub(crate) unsafe fn clear_folds(w: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2::reovim_upcall_l2_fold_clear(w) }
    }
    #[inline]
    pub(crate) unsafe fn clone_folds(source: *mut c_void, target: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2::reovim_upcall_l2_fold_clone(source.cast(), target.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn update_all_folds(w: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2::reovim_upcall_l2_fold_update_all(w) }
    }

    // --- Storage: Memline, Change, Undo, Updates ---
    #[inline]
    pub(crate) unsafe fn delete_first_line() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_ml_delete_current(1, 0);
        }
    }
    #[inline]
    pub(crate) unsafe fn delete_buffer_line(line: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_ml_delete_current(line, 0);
        }
    }
    #[inline]
    pub(crate) unsafe fn deleted_lines(count: i32) {
        // SAFETY: caller upholds current-buffer state preconditions of `change_line_marks`.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_change_line_marks(1, count, true) }
    }
    #[inline]
    pub(crate) unsafe fn unchanged_buffer(buffer: *mut c_void) {
        // SAFETY: caller upholds non-null buffer pointer preconditions of `change_unchanged`.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_change_unchanged(buffer, true, true) }
    }
    #[inline]
    pub(crate) unsafe fn unchanged_buffer_full(buffer: *mut c_void, ff: bool, always: bool) {
        // SAFETY: caller upholds non-null buffer pointer preconditions of `change_unchanged`.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_change_unchanged(buffer, ff, always) }
    }
    #[inline]
    pub(crate) unsafe fn mark_buffer_changed(buffer: *mut c_void) {
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_change_modified(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn buffer_save_ff(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_change_save_format(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn memline_setname(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_storage_set_name(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn close_memline(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_storage_close(buffer, 1) }
    }
    #[inline]
    pub(crate) unsafe fn memline_timestamp(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_storage_update_header(buffer, 0) }
    }
    #[inline]
    pub(crate) unsafe fn write_preserve(buffer: *mut c_void, sync: bool) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_storage_preserve(buffer, sync) }
    }
    #[inline]
    pub(crate) unsafe fn percent_swap_name(dir: *mut u8, end: *mut u8, name: *const u8) -> *mut u8 {
        // SAFETY: caller upholds valid C buffer and path pointer preconditions of `storage_percent_name`.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_storage_percent_name(dir, end, name) }
    }
    #[inline]
    pub(crate) unsafe fn file_in_directory(fname: *mut u8, dname: *mut u8) -> *mut u8 {
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_storage_file_in_directory(fname, dname)
        }
    }
    #[inline]
    pub(crate) unsafe fn sync_undo() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_undo_sync(false) }
    }
    #[inline]
    pub(crate) unsafe fn clear_buffer_undo(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_undo_clear_and_free(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn write_undo_unchanged(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_undo_unchanged(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn write_undo_save_number(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_undo_save_number(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn write_undo(buffer: *mut c_void, hash: *mut u8) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l2_storage::reovim_upcall_l2s_undo_write_file(
                ptr::null(),
                false,
                buffer,
                hash,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn notify_buffer_unload(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_update_unload(buffer, false) }
    }
    #[inline]
    pub(crate) unsafe fn free_buffer_callbacks(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_update_free(buffer) }
    }

    // --- Completion / Input / Normal mode / Motion ---
    #[inline]
    pub(crate) unsafe fn locked() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_text_or_buf_locked() }
    }
    #[inline]
    pub unsafe fn text_locked() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_text_locked() }
    }
    #[inline]
    pub(crate) unsafe fn compute_cmdrow() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_compute_cmdrow() }
    }
    #[inline]
    pub(crate) unsafe fn current_buffer_locked() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_curbuf_locked() }
    }
    #[inline]
    pub(crate) unsafe fn completion_fuzzy(pattern: *mut u8) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_cmdline_fuzzy_complete(pattern) }
    }
    #[inline]
    pub(crate) unsafe fn text_or_buffer_locked() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_nm_check_text_or_curbuf_locked(
                ptr::null_mut(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn identify(first: i32, second: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_nm_do_nv_ident(first, second) }
    }
    #[inline]
    pub(crate) unsafe fn find_identifier(text: *mut *mut u8) -> usize {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_nm_find_ident_under_cursor(
                text.cast(),
                FIND_IDENT,
                ptr::null_mut(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn show_command_key(key: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_nm_add_to_showcmd(key);
        }
    }
    #[inline]
    pub(crate) unsafe fn real_state() -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_st_get_real_state() }
    }
    #[inline]
    pub(crate) unsafe fn read_key() -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_plain_vgetc() }
    }
    #[inline]
    pub(crate) unsafe fn buffer_read_key() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_vgetc();
        }
    }
    #[inline]
    pub(crate) unsafe fn list_poll() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck() }
    }
    #[inline]
    pub(crate) unsafe fn cursor_down(w: *mut c_void, n: i32) {
        // SAFETY: link-time L5 input upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_edit_cursor_down_inner(w, n, false) }
    }
    #[inline]
    pub(crate) unsafe fn cursor_up(w: *mut c_void, n: i32) {
        // SAFETY: link-time L5 input upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_edit_cursor_up_inner(w, n, false) }
    }
    #[inline]
    pub(crate) unsafe fn begin_start_line() {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_edit_beginline(1 | 2) }
    }

    // --- Syntax, Regex, Extmark, Statusline, Command, ExEval, Runtime, Event, Search ---
    #[inline]
    pub(crate) unsafe fn reset_syntax(w: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l3::reovim_upcall_l3_reset_synblock(w) }
    }
    #[inline]
    pub(crate) unsafe fn clear_buffer_syntax(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            let syn = field::<c_void>(buffer, super::BUF_SYNTAX);
            crate::upcalls_l3::reovim_upcall_l3_syntax_clear(syn)
        }
    }
    #[inline]
    pub(crate) unsafe fn regex_compile(pattern: *mut u8) -> *mut c_void {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            let magic = crate::options::reovim_magic_isset();
            crate::upcalls_l3::reovim_upcall_l3_vim_regcomp(
                pattern,
                if magic { RE_MAGIC } else { 0 },
            )
            .cast()
        }
    }
    #[inline]
    pub(crate) unsafe fn regex_execute(matched: *mut c_void, name: *mut u8) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l3::reovim_upcall_l3_vim_regexec_string(matched.cast(), name, 0, false)
        }
    }
    #[inline]
    pub(crate) unsafe fn free_extmarks(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2::reovim_upcall_l2_extmark_free_all(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn clear_click(p: *mut c_void, n: usize) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_stl_clear_click_defs(p.cast(), n) }
    }
    #[inline]
    pub(crate) unsafe fn build_title(
        window: *mut c_void,
        output: *mut u8,
        size: usize,
        format: *mut u8,
        icon: bool,
        width: i32,
    ) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_stl_build_stl_str_hl(
                window,
                output,
                size,
                format,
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
    #[inline]
    pub(crate) unsafe fn command(cmd: *const u8) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(cmd);
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_trailing_error(argument: *mut u8) -> *mut u8 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_ex_errmsg(
                c"E488: Trailing characters: %s".as_ptr().cast(),
                argument,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cleanup_enter(context: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_enter_cleanup(context) }
    }
    #[inline]
    pub(crate) unsafe fn cleanup_leave(context: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_leave_cleanup(context) }
    }
    #[inline]
    pub(crate) unsafe fn modeline_push(line: i32) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
    pub(crate) unsafe fn modeline_pop(_length: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_estack_pop() }
    }
    #[inline]
    pub(crate) unsafe fn exit_editor() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::event::lifecycle::leave::getout(0) }
    }
    #[inline]
    pub unsafe fn job_running(id: u64) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::event::channel::reovim_channel_job_running_native(id) }
    }
    #[inline]
    pub(crate) unsafe fn find_path_pattern(
        text: *mut u8,
        len: usize,
        first: bool,
        any: bool,
        count: i32,
    ) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l3::reovim_upcall_l3_find_pattern_in_path(
                text,
                0,
                len,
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
    pub(crate) unsafe fn write_user_id() -> u64 {
        #[cfg(unix)]
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            super::getuid() as u64
        }
        #[cfg(not(unix))]
        {
            0
        }
    }
    #[inline]
    pub(crate) unsafe fn write_group_id() -> u64 {
        #[cfg(unix)]
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            super::getgid() as u64
        }
        #[cfg(not(unix))]
        {
            0
        }
    }

    // --- Wave 3 additions ---
    #[inline]
    pub(crate) unsafe fn free_string_option(value: *mut u8) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::options::strings::reovim_free_string_option(value) }
    }
    #[inline]
    pub(crate) unsafe fn write_bytes_native(fd: i32, buf: *mut u8, len: usize) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::descriptors::write_eintr(fd, buf, len) as i32 }
    }
    #[inline]
    pub(crate) unsafe fn delete_buffer_diff(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l2::reovim_upcall_l2_diff_buf_delete(
                buffer,
                super::need_diff_redraw.get().cast(),
                super::UPDATE_VALID,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn show_api_error(p: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            let e = p.cast::<ApiError>();
            if !(*e).message.is_null() {
                crate::message::emsg((*e).message);
                crate::allocation::xfree((*e).message.cast());
                (*e).message = ptr::null_mut();
            }
            (*e).kind = super::ERROR_NONE;
        }
    }
    #[inline]
    pub(crate) unsafe fn write_readonly_message(cpoption: bool) -> *mut u8 {
        let s = if cpoption {
            c"is read-only (cannot override: \"W\" in 'cpoptions')"
        } else {
            c"is read-only (add ! to override)"
        };
        s.as_ptr().cast_mut().cast()
    }
    #[inline]
    pub(crate) unsafe fn write_error_text(kind: i32) -> *const u8 {
        let s = match kind {
            0 => c"Interrupted",
            1 => c"E667: Fsync failed: %s",
            2 => c"E513: Write error, conversion failed (make 'fenc' empty to override)",
            _ => c"E514: Write error (file system full?)",
        };
        s.as_ptr().cast()
    }
    #[inline]
    pub(crate) unsafe fn write_event_error(kind: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            match kind {
                0 => {
                    let bt = load::<*const u8>(
                        *super::host::current_buf(),
                        crate::value::window::CLEANUP_B_P_BT,
                    );
                    let s = if bt.is_null() {
                        ""
                    } else {
                        CStr::from_ptr(bt.cast()).to_str().unwrap_or("")
                    };
                    emit_fmt_msg(
                        &format!("E676: No matching autocommands for buftype={s} buffer"),
                        true,
                    );
                }
                1 => {
                    crate::message::emsg(
                        c"E203: Autocommands deleted or unloaded buffer to be written"
                            .as_ptr()
                            .cast(),
                    );
                }
                _ => {
                    crate::message::emsg(
                        c"E204: Autocommand changed number of lines in unexpected way"
                            .as_ptr()
                            .cast(),
                    );
                }
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn write_patch_error(kind: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            match kind {
                0 => {
                    crate::message::emsg(
                        c"E205: Patchmode: can't save original file".as_ptr().cast(),
                    );
                }
                1 => {
                    crate::message::emsg(
                        c"E206: Patchmode: can't touch empty original file"
                            .as_ptr()
                            .cast(),
                    );
                }
                _ => {
                    crate::message::emsg(c"E207: Can't delete backup file".as_ptr().cast());
                }
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn write_conversion_error_line(message: *mut u8, line: i32) {
        let text = format!(
            "E513: Write error, conversion failed in line {line} (make 'fenc' empty to override)"
        );
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            cstr_copy(message, 300, text.as_bytes());
        }
    }

    // --- Pass-2 collapsed callbacks ---
    #[inline]
    pub(crate) unsafe fn check_dict(args: *const Value, idx: i32) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_nonnull_dict(args, idx) }
    }
    #[inline]
    pub(crate) unsafe fn conceal_line(w: *mut c_void, line: i32) -> bool {
        // SAFETY: caller upholds window pointer and line index preconditions of `decor_conceal_line`.
        unsafe { crate::upcalls_l2::reovim_upcall_l2_decor_conceal_line(w, line, false) }
    }
    #[inline]
    pub(crate) unsafe fn vars_clear(ht: *mut HashTable) {
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_clear(ht);
        }
    }
    #[inline]
    pub(crate) unsafe fn unref_var_dict(dict: *mut Dict) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_unref_dict(dict);
        }
    }
    #[inline]
    pub(crate) unsafe fn destroy_grid(handle: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l6_ui::reovim_upcall_l6u_c_grid_destroy(handle.into());
        }
    }
    #[inline]
    pub(crate) unsafe fn free_grid(g: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_free(g.cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn popup_flush() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_ui_flush() }
    }
    #[inline]
    pub(crate) unsafe fn layout_error(err: *mut c_void, kind: i32) {
        let text: &'static core::ffi::CStr = match kind {
            0 => c"E1159: Cannot split a window when closing the buffer",
            1 => c"E1312: Not allowed to change the window layout in this autocmd",
            2 => c"E242: Can't split a window while closing another",
            _ => c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits",
        };
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            let api_err = err.cast::<ApiError>();
            if (*api_err).kind == -1 {
                (*api_err).kind = 0; // kErrorTypeException
                (*api_err).message = crate::allocation::xstrdup(text.as_ptr().cast());
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn close_current_tab() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_ex_close_tab(1);
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_virttext(p: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l2::reovim_upcall_l2_clear_virttext(p);
        }
    }
    #[inline]
    pub(crate) unsafe fn assign_grid(g: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_assign_handle(g.cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn init_vars(d: *mut Dict, v: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_init_var_dict(d, v.cast(), 1);
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_matches(p: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l3::reovim_upcall_l3_match_clear_matches(p);
        }
    }
    #[inline]
    pub(crate) unsafe fn script_aborting() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_aborting() }
    }
    #[inline]
    pub(crate) unsafe fn can_abandon(b: *mut c_void, force: bool) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_can_abandon(b, force) }
    }
    #[inline]
    pub(crate) unsafe fn dialog_changed(b: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_dialog_changed(b, false);
        }
    }
    #[inline]
    pub(crate) unsafe fn get_event(s: *mut c_void) -> *mut Dict {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_p_get_v_event(s.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn restore_event(event: *mut Dict, s: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_p_restore_v_event(event, s.cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn close_grid(grid: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l6_ui::reovim_upcall_l6u_c_win_close(grid.into());
        }
    }
    #[inline]
    pub(crate) unsafe fn alloc_window_grid(w: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_win_grid_alloc(w);
        }
    }
    #[inline]
    pub unsafe fn status_redraw_all() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all() }
    }
    #[inline]
    pub(crate) unsafe fn edit_filename(name: *const u8) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_ecmd(
                0,
                name.cast_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                0x01,
                ptr::null_mut(),
            )
        }
    }
    #[inline]
    pub unsafe fn buffer_empty(b: *mut c_void) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_empty(b) }
    }
    #[inline]
    pub(crate) unsafe fn buffer_in_use_error(name: *mut u8) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            let s = if name.is_null() {
                "[No Name]"
            } else {
                CStr::from_ptr(name.cast()).to_str().unwrap_or("")
            };
            emit_fmt_msg(
                &format!("E937: Attempt to delete a buffer that is in use: {s}"),
                true,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn edit_scratch(number: i32) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
    pub(crate) unsafe fn clear_keymap(ga: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_dig_keymap_ga_clear(ga.cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn free_regex(regex: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l3::reovim_upcall_l3_regex_free_program(regex.cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn free_callback(cb: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(cb.cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_complete_callbacks(cb: *mut c_void, count: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_compl_clear_cpt(cb, count);
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_user_commands(commands: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_uc_clear(commands) }
    }
    #[inline]
    pub(crate) unsafe fn clear_buffer_mappings(buffer: *mut c_void, abbrev: bool) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_map_clear_mode(buffer, 0xff, true, abbrev);
        }
    }
    #[inline]
    pub(crate) unsafe fn new_tab_command() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_ex_new_tab();
        }
    }
    #[inline]
    pub(crate) unsafe fn get_file(number: i32, mark: i32, line: i32, force: i32) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
    pub(crate) unsafe fn adjust_cleared_marks(buffer: *mut c_void, count: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_adjust_buf(
                buffer, 1, count, MAXLNUM, -count, false, 0, 2,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn empty_edit(force: i32, window: *mut c_void) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_ecmd(
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                if force != 0 { 0x08 } else { 0 },
                window,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn in_indent(extra: i32) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_i_inindent(extra) }
    }
    #[inline]
    pub(crate) unsafe fn read_comparison_file(
        full: *mut u8,
        shortname: *mut u8,
        args: *mut c_void,
    ) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l2::reovim_upcall_l2_readfile(
                full,
                shortname,
                0,
                0,
                MAXLNUM,
                args.cast(),
                0x01 | 0x10,
                false,
            )
        }
    }
    #[inline]
    pub unsafe fn buffer_poll() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck() }
    }
    #[inline]
    pub(crate) unsafe fn read_open_file(
        full: *mut u8,
        name: *mut u8,
        args: *mut c_void,
        flags: i32,
        silent: bool,
    ) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l2::reovim_upcall_l2_readfile(
                full,
                name,
                0,
                0,
                MAXLNUM,
                args.cast(),
                flags,
                silent,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_parse_cino(buffer: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn title_redrawing() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redrawing() }
    }
    #[inline]
    pub unsafe fn list_message_filtered(name: *mut u8) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::message::reovim_message_filtered(name) }
    }
    #[inline]
    pub(crate) unsafe fn sort_buffer_list(buffers: *mut *mut c_void, count: usize) {
        if count <= 1 || buffers.is_null() {
            return;
        }
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            let slice = core::slice::from_raw_parts_mut(buffers, count);
            let off = crate::value::window::BUFFER_LAST_USED;
            // Stable descending insertion sort over the buffer list; avoids monomorphizing
            // `alloc::slice::sort_by` for this small cold list.
            for i in 1..slice.len() {
                let item = slice[i];
                let key = load::<i64>(item, off);
                let mut j = i;
                while j > 0 && load::<i64>(slice[j - 1], off) < key {
                    slice[j] = slice[j - 1];
                    j -= 1;
                }
                slice[j] = item;
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn close_terminal_dialog(buffer: *mut c_void) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_close_terminal(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn completion_fuzzy_match(name: *mut u8, pattern: *mut u8) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l3::reovim_upcall_l3_fuzzy_match_str(name, pattern) }
    }
    #[inline]
    pub(crate) unsafe fn completion_fuzzy_strings(
        matches: *mut c_void,
        strings: *mut *mut *mut u8,
        count: i32,
    ) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l3::reovim_upcall_l3_fuzzymatches_to_strmatches(
                matches.cast(),
                strings,
                count,
                false,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn sort_buffer_completions(matches: *mut c_void, count: usize) {
        if count <= 1 || matches.is_null() {
            return;
        }
        #[repr(C)]
        struct Entry {
            buffer: *mut c_void,
            name: *mut u8,
        }
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            let slice = core::slice::from_raw_parts_mut(matches.cast::<Entry>(), count);
            let off = crate::value::window::BUFFER_LAST_USED;
            // Stable descending insertion sort over buffer completions.
            for i in 1..slice.len() {
                let item = Entry {
                    buffer: slice[i].buffer,
                    name: slice[i].name,
                };
                let key = load::<i64>(item.buffer, off);
                let mut j = i;
                while j > 0 && load::<i64>(slice[j - 1].buffer, off) < key {
                    slice[j].buffer = slice[j - 1].buffer;
                    slice[j].name = slice[j - 1].name;
                    j -= 1;
                }
                slice[j] = item;
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn copy_file_xattr(name: *mut u8, backup: *mut u8) {
        #[cfg(target_os = "linux")]
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::filesystem::attributes::os_copy_xattr(name, backup);
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (name, backup);
        }
    }
    #[inline]
    pub(crate) unsafe fn write_check_secure() -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure() }
    }
    #[inline]
    pub(crate) unsafe fn write_skip_file(list: *mut u8, sfname: *mut u8, ffname: *mut u8) -> bool {
        let mut buf = [0u8; 4096];
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l2::reovim_upcall_l2_match_file_pat_list(
                list,
                sfname,
                ffname,
                buf.as_mut_ptr(),
                buf.len(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_fsync(fd: i32) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::filesystem::operations::os_fsync(fd) }
    }
    #[inline]
    pub(crate) unsafe fn write_character_convert(
        encoding: *mut u8,
        temp: *mut u8,
        name: *mut u8,
    ) -> i32 {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_charconvert(
                c"utf-8".as_ptr().cast(),
                encoding,
                temp,
                name,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_should_abort(retcode: i32) -> bool {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_should_abort(retcode) }
    }
    #[inline]
    pub(crate) unsafe fn split_clear_message() {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            let rows = *super::host::rows();
            *crate::message::host::message_row() = rows - 1;
            *crate::message::host::column() = *crate::message::host::ruler_column();
            crate::message::reovim_msg_clr_eos_force();
            crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col();
            *crate::message::host::message_row() = rows - 1;
            *crate::message::host::column() = 0;
        }
    }
    #[inline]
    pub(crate) unsafe fn default_fmark() -> *mut c_void {
        static DEFAULT_FMARK: SyncCell<crate::value::abi_types::Mark> =
            SyncCell::new(crate::value::abi_types::Mark {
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
            });
        DEFAULT_FMARK.get().cast()
    }
    #[inline]
    pub(crate) unsafe fn emit_write_error(kind: i32, num: *const u8, message: *mut u8, error: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            let msg_s = if message.is_null() {
                ""
            } else {
                CStr::from_ptr(message.cast()).to_str().unwrap_or("")
            };
            let num_s = if num.is_null() {
                ""
            } else {
                CStr::from_ptr(num.cast()).to_str().unwrap_or("")
            };
            let io_s = if super::IO_BUFFER.is_null() {
                ""
            } else {
                CStr::from_ptr(super::IO_BUFFER.cast())
                    .to_str()
                    .unwrap_or("")
            };
            let err_ptr = UvError(error).message_ptr();
            let err_s = if err_ptr.is_null() {
                ""
            } else {
                CStr::from_ptr(err_ptr.cast()).to_str().unwrap_or("")
            };
            match kind {
                0 => emit_fmt_msg(&format!("{num_s}: {io_s}{msg_s}: {err_s}"), true),
                1 => emit_fmt_msg(&format!("{num_s}: {io_s}{msg_s}"), true),
                2 => {
                    let formatted = msg_s.replacen("%s", err_s, 1);
                    emit_fmt_msg(&formatted, true);
                }
                _ => {
                    crate::message::emsg(message);
                }
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn mkdir_backup_error(failed: *mut u8, error: i32) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            let f_s = if failed.is_null() {
                ""
            } else {
                CStr::from_ptr(failed.cast()).to_str().unwrap_or("")
            };
            let err_ptr = UvError(error).message_ptr();
            let err_s = if err_ptr.is_null() {
                ""
            } else {
                CStr::from_ptr(err_ptr.cast()).to_str().unwrap_or("")
            };
            emit_fmt_msg(
                &format!("E303: Unable to create directory \"{f_s}\" for backup file: {err_s}"),
                true,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_is_fifo(name: *mut u8) -> bool {
        #[cfg(unix)]
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            let perm = crate::filesystem::os_getperm(name);
            if perm < 0 {
                return false;
            }
            let ftype = perm & 0o170000;
            if ftype == 0o010000 || ftype == 0o140000 {
                return true;
            }
            if ftype == 0o020000 && !name.is_null() {
                let bytes = CStr::from_ptr(name.cast()).to_bytes();
                if let Some(rest) = bytes.strip_prefix(b"/dev/fd/")
                    && !rest.is_empty()
                    && rest.iter().all(u8::is_ascii_digit)
                    && (rest.len() > 1 || !matches!(rest[0], b'0' | b'1' | b'2'))
                {
                    return true;
                }
            }
            false
        }
        #[cfg(not(unix))]
        {
            let _ = name;
            false
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_number_overflow() {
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
    use super::copy_cstr_into;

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
}
