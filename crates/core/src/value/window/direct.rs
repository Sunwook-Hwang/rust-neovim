//! Direct Rust implementations of collapsed `WindowHost` callbacks.
use super::*;
use crate::runtime_rs::uv::error::UvError;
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

#[inline]
unsafe fn opt_host() -> *const crate::options::OptionHost {
    crate::host_tables::option()
}

#[inline]
unsafe fn msg_host() -> *const crate::message::Host {
    &raw const super::reovim_message_core_host
}

#[inline]
unsafe fn ui_host() -> *const crate::ui::UiHost {
    &raw const super::reovim_ui_host
}

#[inline]
unsafe fn screen_host() -> *const crate::screen::ScreenHost {
    unsafe { (*opt_host()).screen() }
}

#[inline]
unsafe fn normal_host() -> *const crate::value::normal_mode::NormalHost {
    &raw const super::reovim_normal_mode_host
}

#[inline]
unsafe fn fold_host() -> *const crate::fold::Host {
    &raw const super::reovim_fold_host
}

#[inline]
unsafe fn cstr_copy(dst: *mut u8, cap: usize, src: &[u8]) -> usize {
    if cap == 0 {
        return 0;
    }
    let n = src.len().min(cap - 1);
    unsafe {
        ptr::copy_nonoverlapping(src.as_ptr(), dst, n);
        *dst.add(n) = 0;
    }
    n
}

#[inline]
unsafe fn emit_fmt_msg(msg: &str, is_err: bool) {
    let bytes = msg.as_bytes();
    let mut stack = [0u8; 512];
    if bytes.len() < stack.len() {
        stack[..bytes.len()].copy_from_slice(bytes);
        stack[bytes.len()] = 0;
        unsafe {
            if is_err {
                crate::message::emsg(stack.as_ptr());
            } else {
                crate::message::reovim_msg(stack.as_ptr(), 0, msg_host());
            }
        }
    } else {
        let mut owned = Vec::with_capacity(bytes.len() + 1);
        owned.extend_from_slice(bytes);
        owned.push(0);
        unsafe {
            if is_err {
                crate::message::emsg(owned.as_ptr());
            } else {
                crate::message::reovim_msg(owned.as_ptr(), 0, msg_host());
            }
        }
    }
}

impl WindowHost {
    // --- Window-internal circular callbacks ---
    #[inline]
    pub(crate) unsafe fn buffer_type(&self, b: *mut c_void, terminal: bool) -> bool {
        unsafe {
            crate::storage::buffer::reovim_buffer_type(
                b,
                if terminal { 3 } else { 2 },
                (&raw const super::reovim_storage_buffer_host).cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn prompt(&self, b: *mut c_void) -> bool {
        unsafe {
            crate::storage::buffer::reovim_buffer_type(
                b,
                4,
                (&raw const super::reovim_storage_buffer_host).cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn autochdir(&self) {
        unsafe { super::frame::reovim_do_autochdir(self) }
    }
    #[inline]
    pub(crate) unsafe fn buffer_hide(&self, b: *mut c_void) -> bool {
        unsafe { super::frame::reovim_buf_hide(b, self) }
    }
    #[inline]
    pub(crate) unsafe fn new_buffer(&self) -> *mut c_void {
        unsafe {
            super::frame::reovim_buflist_new(
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                super::LISTED_BUFFER_CREATION_FLAG,
                self,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn goto_buffer(&self, number: i32) {
        unsafe {
            super::frame::reovim_do_buffer_ext(
                super::GOTO_BUFFER_ACTION,
                super::BUFFER_FIRST_START,
                super::BUFFER_FORWARD,
                number,
                0,
                self,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn find_buffer(&self, number: i32) -> *mut c_void {
        unsafe { super::frame::reovim_buflist_findnr(number, self) }
    }
    #[inline]
    pub(crate) unsafe fn edit_alternate(&self, number: i32) {
        unsafe {
            super::frame::reovim_buflist_getfile(number, 0, super::GETFILE_ALT, 0, self);
        }
    }
    #[inline]
    pub(crate) unsafe fn find_filename_buffer(&self, name: *const u8) -> *mut c_void {
        unsafe { super::frame::reovim_buflist_findname_exp(name.cast_mut(), self) }
    }
    #[inline]
    pub(crate) unsafe fn sort_floats(&self, items: *mut *mut c_void, count: usize) {
        unsafe { super::frame::reovim_window_sort_floats(items, count) }
    }
    #[inline]
    pub(crate) unsafe fn init_changedtick(&self, b: *mut c_void) {
        unsafe {
            crate::storage::buffer::reovim_storage_buffer_init_tick(
                b,
                (&raw const super::reovim_storage_buffer_host).cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn reset_title(&self) {
        unsafe {
            crate::storage::buffer::reovim_buffer_reset_title(
                (&raw const super::reovim_storage_buffer_host).cast(),
            )
        }
    }

    // --- Pure Rust / Filesystem / Paths / SHA256 / Environment / Time / Allocation ---
    #[inline]
    pub(crate) unsafe fn dirname(&self, buf: *mut u8, capacity: usize) -> i32 {
        unsafe { crate::filesystem::operations::reovim_os_dirname(buf, capacity) }
    }
    #[inline]
    pub(crate) unsafe fn chdir(&self, path: *const u8) -> i32 {
        unsafe { crate::filesystem::executable::reovim_os_chdir(path, 0) }
    }
    #[inline]
    pub(crate) unsafe fn file_id(&self, name: *mut u8, id: *mut c_void) -> bool {
        unsafe { crate::filesystem::reovim_os_fileid(name, id.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn compare_filename(&self, a: *const u8, b: *const u8) -> i32 {
        unsafe { crate::paths::native_paths().fnamecmp(a, b) }
    }
    #[inline]
    pub(crate) unsafe fn full_name(&self, name: *mut u8) -> *mut u8 {
        unsafe { crate::paths::full_name_save(name, cfg!(unix)) }
    }
    #[inline]
    pub(crate) unsafe fn slash_adjust(&self, name: *mut u8) {
        #[cfg(windows)]
        unsafe {
            crate::paths::native_paths().slash_adjust(name);
        }
        #[cfg(not(windows))]
        {
            let _ = name;
        }
    }
    #[inline]
    pub(crate) unsafe fn after_path_separator(&self, start: *mut u8, end: *mut u8) -> bool {
        unsafe { crate::paths::after_pathsep(start, end) }
    }
    #[inline]
    pub(crate) unsafe fn title_path_tail(&self, path: *const u8) -> *mut u8 {
        unsafe { crate::paths::path_tail(path) }
    }
    #[inline]
    pub(crate) unsafe fn buffer_home_replace(
        &self,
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
    #[inline]
    pub(crate) unsafe fn node_type(&self, name: *mut u8) -> i32 {
        unsafe { crate::filesystem::executable::reovim_os_nodetype(name) }
    }
    #[inline]
    pub(crate) unsafe fn get_permissions(&self, path: *const u8) -> i32 {
        unsafe { crate::filesystem::reovim_os_getperm(path) }
    }
    #[inline]
    pub(crate) unsafe fn is_directory(&self, path: *const u8) -> bool {
        unsafe { crate::filesystem::reovim_os_isdir(path) }
    }
    #[inline]
    pub(crate) unsafe fn file_info(&self, name: *mut u8, info: *mut c_void) -> bool {
        unsafe { crate::filesystem::reovim_os_fileinfo(name, info.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn file_hardlinks(&self, info: *mut c_void) -> u64 {
        unsafe { crate::filesystem::reovim_os_fileinfo_hardlinks(info.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn file_info_link(&self, name: *mut u8, info: *mut c_void) -> bool {
        unsafe { crate::filesystem::reovim_os_fileinfo_link(name, info.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn file_info_same(&self, first: *mut c_void, second: *mut c_void) -> bool {
        unsafe { crate::filesystem::reovim_os_fileinfo_id_equal(first.cast(), second.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn open_file(&self, name: *mut u8, flags: i32, mode: i32) -> i32 {
        unsafe { crate::filesystem::descriptors::reovim_os_open(name, flags, mode) }
    }
    #[inline]
    pub(crate) unsafe fn close_file(&self, fd: i32) -> i32 {
        unsafe { crate::filesystem::descriptors::reovim_os_close(fd) }
    }
    #[inline]
    pub(crate) unsafe fn write_close_descriptor(&self, fd: i32) -> i32 {
        unsafe { crate::filesystem::descriptors::reovim_os_close(fd) }
    }
    #[inline]
    pub(crate) unsafe fn remove_file(&self, name: *mut u8) -> i32 {
        unsafe { crate::filesystem::operations::reovim_os_remove(name) }
    }
    #[inline]
    pub(crate) unsafe fn file_exists(&self, name: *mut u8) -> bool {
        unsafe { crate::filesystem::reovim_os_path_exists(name) }
    }
    #[inline]
    pub(crate) unsafe fn copy_file(&self, name: *mut u8, backup: *mut u8) -> i32 {
        unsafe {
            crate::filesystem::operations::reovim_os_copy(name, backup, UV_FS_COPYFILE_FICLONE)
        }
    }
    #[inline]
    pub(crate) unsafe fn set_permissions(&self, name: *mut u8, mode: i32) -> i32 {
        unsafe { crate::filesystem::operations::reovim_os_setperm(name, mode) }
    }
    #[inline]
    pub(crate) unsafe fn set_file_owner(&self, name: *mut u8, owner: u64, group: u64) -> i32 {
        unsafe { crate::filesystem::operations::reovim_os_chown(name, owner as _, group as _) }
    }
    #[inline]
    pub(crate) unsafe fn set_descriptor_owner(&self, fd: i32, owner: u64, group: u64) -> i32 {
        unsafe { crate::filesystem::operations::reovim_os_fchown(fd, owner as _, group as _) }
    }
    #[inline]
    pub(crate) unsafe fn set_file_times(&self, name: *mut u8, access: f64, modified: f64) -> i32 {
        unsafe { crate::filesystem::operations::reovim_os_file_settime(name, access, modified) }
    }
    #[inline]
    pub(crate) unsafe fn set_file_acl(&self, name: *mut u8, acl: *mut c_void) {
        crate::filesystem::attributes::reovim_os_set_acl(name, acl)
    }
    #[inline]
    pub(crate) unsafe fn write_get_acl(&self, name: *mut u8) -> *mut c_void {
        crate::filesystem::attributes::reovim_os_get_acl(name)
    }
    #[inline]
    pub(crate) unsafe fn write_free_acl(&self, acl: *mut c_void) {
        crate::filesystem::attributes::reovim_os_free_acl(acl)
    }
    #[inline]
    pub(crate) unsafe fn file_is_writable(&self, name: *mut u8) -> bool {
        unsafe { crate::filesystem::reovim_os_file_is_writable(name) != 0 }
    }
    #[inline]
    pub(crate) unsafe fn mkdir_backup(&self, path: *mut u8, failed: *mut *mut u8) -> i32 {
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
    pub(crate) unsafe fn write_hash_start(&self, context: *mut c_void) {
        unsafe { crate::codec::sha256::reovim_sha256_start(context.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn write_hash_update(
        &self,
        context: *mut c_void,
        bytes: *mut u8,
        len: usize,
    ) {
        unsafe { crate::codec::sha256::reovim_sha256_update(context.cast(), bytes, len) }
    }
    #[inline]
    pub(crate) unsafe fn write_hash_finish(&self, context: *mut c_void, hash: *mut u8) {
        unsafe { crate::codec::sha256::reovim_sha256_finish(context.cast(), hash) }
    }
    #[inline]
    pub(crate) unsafe fn write_try_malloc(&self, size: usize) -> *mut u8 {
        unsafe {
            crate::allocation::reovim_verbose_try_malloc(
                size,
                &raw const super::reovim_allocation_host,
            )
            .cast()
        }
    }
    #[inline]
    pub(crate) unsafe fn vim_version(&self) -> i32 {
        crate::version::reovim_min_vim_version()
    }
    #[inline]
    pub(crate) unsafe fn list_text_width(&self, text: *mut u8) -> i32 {
        unsafe { crate::text::vim_strsize(text) }
    }
    #[inline]
    pub(crate) unsafe fn digits_int(&self, s: *mut *const u8) -> i32 {
        unsafe {
            crate::value::expression::text::reovim_getdigits_int(
                self.text_host(),
                s.cast(),
                true,
                0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn no_name(&self) -> *mut u8 {
        c"[No Name]".as_ptr().cast_mut().cast()
    }
    #[inline]
    pub(crate) unsafe fn buffer_label(&self, label: i32) -> *mut u8 {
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
    pub(crate) unsafe fn write_error_message(&self, kind: i32) -> *mut u8 {
        let s = if kind == 0 {
            c"is not a file or writable device"
        } else {
            c"is a directory"
        };
        s.as_ptr().cast_mut().cast()
    }
    #[inline]
    pub(crate) unsafe fn format_relative_position(
        &self,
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
        unsafe { cstr_copy(out, size, text.as_bytes()) as i32 }
    }
    #[inline]
    pub(crate) unsafe fn format_arguments(
        &self,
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
        unsafe { cstr_copy(out, size, text.as_bytes()) as i32 }
    }
    #[inline]
    pub(crate) unsafe fn fileinfo_lines(
        &self,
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
        unsafe { cstr_copy(output, size, text.as_bytes()) }
    }
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn list_format_entry(
        &self,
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
        unsafe { cstr_copy(text, size, formatted.as_bytes()) }
    }
    #[inline]
    pub(crate) unsafe fn list_format_line(&self, text: *mut u8, size: usize, line: i64) {
        let formatted = format!("line {line}");
        unsafe {
            cstr_copy(text, size, formatted.as_bytes());
        }
    }
    #[inline]
    pub(crate) unsafe fn write_message_conversion_line(&self, line: i32) {
        let existing = unsafe { CStr::from_ptr(super::IO_BUFFER.cast()) }
            .to_bytes()
            .len();
        let added = format!(" in line {line};");
        if existing < 1024 {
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
    pub(crate) unsafe fn error(&self, kind: i32, text: *const u8) {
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
    pub(crate) unsafe fn clear_keep_msg(&self) {
        unsafe { crate::message::reovim_set_keep_msg(ptr::null(), 0, msg_host()) }
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_error(&self) {
        unsafe {
            crate::message::emsg(
                c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits"
                    .as_ptr()
                    .cast(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn message_flush(&self) {
        unsafe { crate::message::reovim_msg_ui_flush(msg_host()) }
    }
    #[inline]
    pub(crate) unsafe fn move_error(&self, kind: i32) {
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
                        msg_host(),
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
    pub(crate) unsafe fn close_others_message(&self, kind: i32) {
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
                    crate::message::reovim_msg(
                        c"Already only one window".as_ptr().cast(),
                        0,
                        msg_host(),
                    );
                }
                _ => {
                    crate::message::emsg(c"E445: Other window contains changes".as_ptr().cast());
                }
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn close_error(&self, kind: i32) {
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
                    crate::message::reovim_internal_error(
                        c"win_close_othertab()".as_ptr().cast(),
                        msg_host(),
                    );
                }
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn window_command_error(&self, kind: i32, number: i32) {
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
    pub(crate) unsafe fn buffer_write_error(&self) {
        unsafe {
            crate::message::emsg(
                c"E382: Cannot write, 'buftype' option is set"
                    .as_ptr()
                    .cast(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn modified_buffer_error(&self, running: bool, number: i32) {
        unsafe {
            if running {
                crate::message::emsg(
                    c"E948: Job still running (add ! to end the job)"
                        .as_ptr()
                        .cast(),
                );
            } else {
                emit_fmt_msg(
                    &format!(
                        "E89: No write since last change for buffer {number} (add ! to override)"
                    ),
                    true,
                );
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn write_changed_warning(&self) {
        unsafe {
            crate::message::reovim_msg(
                c"WARNING: The file has been changed since reading it!!!"
                    .as_ptr()
                    .cast(),
                HLF_E,
                msg_host(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn pattern_error(&self, match_kind: i32, pattern: *const u8) {
        let p = if pattern.is_null() {
            ""
        } else {
            unsafe { CStr::from_ptr(pattern.cast()) }
                .to_str()
                .unwrap_or("")
        };
        let msg = if match_kind == -2 {
            format!("E93: More than one match for {p}")
        } else {
            format!("E94: No matching buffer for {p}")
        };
        unsafe { emit_fmt_msg(&msg, true) };
    }
    #[inline]
    pub(crate) unsafe fn empty_buffer_error(&self) {
        unsafe {
            crate::message::emsg(c"E90: Cannot unload last buffer".as_ptr().cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn duplicate_buffer_name_error(&self) {
        unsafe {
            crate::message::emsg(c"E95: Buffer with this name already exists".as_ptr().cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_delete_error(&self, action: i32) {
        let msg: &[u8] = if action == super::UNLOAD_BUFFER_ACTION {
            b"E515: No buffers were unloaded"
        } else if action == super::DELETE_BUFFER_ACTION {
            b"E516: No buffers were deleted"
        } else {
            b"E517: No buffers were wiped out"
        };
        unsafe {
            cstr_copy(super::IO_BUFFER, 1024, msg);
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_delete_report(&self, action: i32, count: i32) {
        let verb = if action == super::UNLOAD_BUFFER_ACTION {
            "unloaded"
        } else if action == super::DELETE_BUFFER_ACTION {
            "deleted"
        } else {
            "wiped out"
        };
        let noun = if count == 1 { "buffer" } else { "buffers" };
        unsafe { emit_fmt_msg(&format!("{count} {noun} {verb}"), false) };
    }
    #[inline]
    pub(crate) unsafe fn buffer_autocommand_abort(&self) {
        unsafe {
            crate::message::emsg(
                c"E855: Autocommands caused command to abort"
                    .as_ptr()
                    .cast(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn fileinfo_message(&self, text: *mut u8) {
        unsafe {
            crate::message::reovim_msg(text, 0, msg_host());
        }
    }
    #[inline]
    pub(crate) unsafe fn fileinfo_truncate(&self, text: *mut u8) -> *mut u8 {
        unsafe { crate::message::reovim_msg_trunc(text, false, 0, msg_host()) }
    }
    #[inline]
    pub(crate) unsafe fn fileinfo_keep_message(&self, text: *mut u8) {
        unsafe { crate::message::reovim_set_keep_msg(text, 0, msg_host()) }
    }
    #[inline]
    pub(crate) unsafe fn list_message_kind(&self) {
        unsafe { crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), msg_host()) }
    }
    #[inline]
    pub(crate) unsafe fn list_message_newline(&self) {
        unsafe { crate::message::msg_putchar(b'\n' as i32) }
    }
    #[inline]
    pub(crate) unsafe fn list_message_output(&self, text: *mut u8) {
        unsafe {
            crate::message::reovim_msg_outtrans(text, 0, false, msg_host());
        }
    }
    #[inline]
    pub(crate) unsafe fn switch_buffer_error(&self, kind: i32, count: i32, buffer: *mut c_void) {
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
    pub(crate) unsafe fn write_initial_error(&self, longname: bool) {
        unsafe {
            if longname {
                crate::message::emsg(c"E75: Name too long".as_ptr().cast());
            } else {
                crate::message::emsg(c"E749: Empty buffer".as_ptr().cast());
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn write_interrupt_message(&self) {
        unsafe {
            crate::message::reovim_msg(c"Interrupted".as_ptr().cast(), 0, msg_host());
            crate::ui::reovim_ui_flush(ui_host());
        }
    }
    #[inline]
    pub(crate) unsafe fn write_message_success(&self) -> *mut u8 {
        unsafe {
            crate::message::reovim_msg_progress(
                super::IO_BUFFER,
                c"bufwrite".as_ptr().cast(),
                c"success".as_ptr().cast(),
                0,
                true,
                true,
                msg_host(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_damage_warning(&self) {
        unsafe {
            crate::message::reovim_msg_puts_hl(
                c"\nWARNING: Original file may be lost or damaged\n"
                    .as_ptr()
                    .cast(),
                HLF_E,
                true,
                msg_host(),
            );
            crate::message::reovim_msg_puts_hl(
                c"don't quit the editor until the file is successfully written!"
                    .as_ptr()
                    .cast(),
                HLF_E,
                true,
                msg_host(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn confirm_changed_write(&self) -> i32 {
        unsafe {
            crate::input::prompt::reovim_ask_yesno(
                c"Do you really want to write to it".as_ptr().cast(),
                (*msg_host()).prompt_input(),
            )
        }
    }

    // --- Autocmds ---
    #[inline]
    pub(crate) unsafe fn autocmd(&self, event: i32) {
        unsafe {
            crate::autocmd::apply_autocmds(
                event,
                ptr::null(),
                ptr::null(),
                false,
                *self.current_buf(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn autocmd_null(&self, event: i32) {
        unsafe {
            crate::autocmd::apply_autocmds(event, ptr::null(), ptr::null(), false, ptr::null_mut());
        }
    }
    #[inline]
    pub(crate) unsafe fn autocmd_named(&self, event: i32, name: *const u8, b: *mut c_void) {
        unsafe {
            crate::autocmd::apply_autocmds(event, name, name, false, b);
        }
    }
    #[inline]
    pub(crate) unsafe fn stdin_post(&self, status: *mut i32) {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply_retval(
                107, // EVENT_STDINREADPOST
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                *self.current_buf(),
                status,
                &raw const super::reovim_autocmd_dispatch_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_event_retval(
        &self,
        event: i32,
        buffer: *mut c_void,
        status: *mut i32,
    ) {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply_retval(
                event,
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                buffer,
                status,
                &raw const super::reovim_autocmd_dispatch_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn write_event(
        &self,
        event: i32,
        name: *mut u8,
        io: *mut u8,
        buffer: *mut c_void,
        args: *mut c_void,
    ) -> bool {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply_exarg(
                event,
                name,
                io,
                false,
                buffer,
                args,
                &raw const super::reovim_autocmd_dispatch_host,
            )
        }
    }

    // --- UI / Screen / Compositor / Grid ---
    #[inline]
    pub(crate) unsafe fn ui_tabline(&self) -> bool {
        unsafe { crate::ui::reovim_ui_has(K_UI_TABLINE, ui_host()) }
    }
    #[inline]
    pub(crate) unsafe fn multigrid(&self) -> bool {
        unsafe { crate::ui::reovim_ui_has(K_UI_MULTIGRID, ui_host()) }
    }
    #[inline]
    pub(crate) unsafe fn check_cursor_grid(&self, grid: i32) {
        unsafe { crate::ui::reovim_ui_check_cursor_grid(grid, ui_host()) }
    }
    #[inline]
    pub(crate) unsafe fn redraw(&self, w: *mut c_void) {
        unsafe {
            if !w.is_null() {
                crate::screen::reovim_redraw_later(
                    w,
                    crate::value::window::UPDATE_INVALID,
                    screen_host(),
                );
            } else {
                crate::screen::reovim_redraw_all_later(
                    crate::value::window::UPDATE_INVALID,
                    screen_host(),
                );
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn comp_col(&self) {
        unsafe { crate::screen::reovim_comp_col(screen_host()) }
    }
    #[inline]
    pub(crate) unsafe fn showmode(&self) -> i32 {
        unsafe { crate::screen::reovim_showmode(screen_host()) }
    }
    #[inline]
    pub(crate) unsafe fn must_redraw(&self, kind: i32) {
        unsafe { crate::screen::reovim_set_must_redraw(kind, screen_host()) }
    }
    #[inline]
    pub(crate) unsafe fn remove_grid(&self, grid: *mut c_void) {
        unsafe {
            crate::compositor::reovim_ui_comp_remove_grid(grid.cast(), (*msg_host()).compositor())
        }
    }
    #[inline]
    pub(crate) unsafe fn adjust_layers(&self, index: usize, raise: bool) {
        unsafe {
            crate::compositor::reovim_ui_comp_layers_adjust(
                index,
                raise,
                (*msg_host()).compositor(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn put_grid(
        &self,
        g: *mut c_void,
        row: i32,
        col: i32,
        height: i32,
        width: i32,
        valid: bool,
    ) {
        unsafe {
            crate::compositor::reovim_ui_comp_put_grid(
                g.cast(),
                row,
                col,
                height,
                width,
                valid,
                false,
                (*msg_host()).compositor(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn adjust_grid(
        &self,
        g: *mut c_void,
        r: *mut i32,
        c: *mut i32,
    ) -> *mut c_void {
        unsafe { crate::grid::controller::grid_adjust(g.cast(), r, c).cast() }
    }

    // --- Options ---
    #[inline]
    pub(crate) unsafe fn set_ch(&self, n: i64) {
        unsafe {
            crate::options::reovim_set_option_value(
                K_OPT_CMDHEIGHT,
                crate::options::OptionValue {
                    kind: 1, // kOptValTypeNumber
                    data: crate::options::OptionData { number: n },
                },
                0,
                opt_host(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn preview_buffer_wipe(&self, b: *mut c_void) {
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
                opt_host(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn scratch_options(&self) {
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
                opt_host(),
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
                opt_host(),
            );
            crate::options::reovim_set_option_value_give_err(
                K_OPT_SWAPFILE,
                crate::options::OptionValue {
                    kind: 0, // kOptValTypeBoolean
                    data: crate::options::OptionData { boolean: 0 },
                },
                OPT_LOCAL,
                opt_host(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn scrolloff(&self, w: *mut c_void) -> i64 {
        unsafe { crate::options::reovim_get_scrolloff_value(w, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn clear_options(&self, o: *mut c_void) {
        unsafe { crate::options::reovim_clear_winopt(o, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn copy_options_raw(&self, source: *mut c_void, target: *mut c_void) {
        unsafe { crate::options::reovim_copy_winopt(source, target, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn copy_win_options(&self, old: *mut c_void, new: *mut c_void) {
        unsafe { crate::options::lifecycle::reovim_win_copy_options(old, new) }
    }
    #[inline]
    pub(crate) unsafe fn window_was_set(&self) -> bool {
        unsafe { crate::options::lifecycle::reovim_option_was_set(K_OPT_WINDOW) }
    }
    #[inline]
    pub(crate) unsafe fn write_get_backup_options(&self, buffer: *mut c_void) -> u32 {
        unsafe { crate::options::lifecycle::reovim_get_bkc_flags(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn copy_buffer_options(&self, b: *mut c_void) {
        unsafe { crate::options::reovim_buf_copy_options(b, BCO_ENTER | BCO_NOHELP, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn copy_buffer_options_flags(&self, b: *mut c_void, flags: i32) {
        unsafe { crate::options::reovim_buf_copy_options(b, flags, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn fileinfo_silent(&self) -> bool {
        unsafe { crate::options::reovim_shortmess(SHM_FILEINFO, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn shortmessage_modified(&self) -> bool {
        unsafe { crate::options::reovim_shortmess(SHM_MOD, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn shortmessage_readonly(&self) -> bool {
        unsafe { crate::options::reovim_shortmess(SHM_RO, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn write_shortmessage(&self, flag: i32) -> bool {
        unsafe { crate::options::reovim_shortmess(flag, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn modeline_do_set(&self, arg: *mut u8, flags: i32) -> i32 {
        unsafe { crate::options::reovim_do_set(arg, flags, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn backup_option_part(&self, dirs: *mut *mut u8, out: *mut u8) -> usize {
        unsafe {
            crate::options::reovim_copy_option_part(
                dirs,
                out,
                1024,
                c",".as_ptr().cast_mut().cast(),
                opt_host(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_file_format(&self, buffer: *mut c_void, args: *mut c_void) -> i32 {
        unsafe { crate::options::reovim_get_fileformat_force(buffer, args, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn parse_highlights(&self, w: *mut c_void) {
        unsafe {
            crate::options::reovim_parse_winhl_opt(ptr::null(), w, opt_host());
        }
    }

    // --- Marks (via self.marks_host — ZERO extern statics!) ---
    #[inline]
    pub(crate) unsafe fn set_jumpmark(&self) {
        unsafe {
            crate::value::marks::reovim_setmark(b'\'' as i32, self.marks_host());
        }
    }
    #[inline]
    pub(crate) unsafe fn copy_jumps(&self, old: *mut c_void, new: *mut c_void) {
        unsafe { crate::value::marks::reovim_copy_jumplist(old, new, self.marks_host()) }
    }
    #[inline]
    pub(crate) unsafe fn free_jumps(&self, w: *mut c_void) {
        unsafe { crate::value::marks::reovim_free_jumplist(w, self.marks_host()) }
    }
    #[inline]
    pub(crate) unsafe fn restore_mark_view(&self, m: *mut c_void) {
        unsafe { crate::value::marks::reovim_mark_view_restore(m.cast(), self.marks_host()) }
    }
    #[inline]
    pub(crate) unsafe fn check_mark_names(&self, b: *mut c_void) {
        unsafe { crate::value::marks::reovim_fmarks_check_names(b, self.marks_host()) }
    }
    #[inline]
    pub(crate) unsafe fn clear_buffer_mark(&self, m: *mut c_void) {
        unsafe { crate::value::marks::reovim_clear_fmark(m.cast(), 0, self.marks_host()) }
    }
    #[inline]
    pub(crate) unsafe fn clear_all_buffer_marks(&self, b: *mut c_void) {
        unsafe { crate::value::marks::reovim_clrallmarks(b, 0, self.marks_host()) }
    }
    #[inline]
    pub(crate) unsafe fn buffer_set_last_cursor(&self, w: *mut c_void) {
        unsafe { crate::value::marks::reovim_set_last_cursor(w, self.marks_host()) }
    }

    // --- Diff ---
    #[inline]
    pub(crate) unsafe fn buffer_diffmode(&self, buffer: *mut c_void) -> bool {
        unsafe { crate::diff::reovim_diff_mode_buf(buffer, crate::diff::diff_tabs()) }
    }
    #[inline]
    pub(crate) unsafe fn add_buffer_diff(&self, buffer: *mut c_void) {
        unsafe {
            crate::diff::reovim_diff_buf_add(buffer, crate::diff::diff_tabs());
        }
    }

    // --- Fold ---
    #[inline]
    pub(crate) unsafe fn deepest_nesting(&self, w: *mut c_void) -> i32 {
        unsafe {
            crate::fold::reovim_fold_deepest_window(w, super::reovim_fold_query_host.control())
        }
    }
    #[inline]
    pub(crate) unsafe fn delete_folds(&self, b: *mut c_void, folds: *mut c_void) {
        unsafe { crate::fold::reovim_fold_delete_tree(b, folds.cast(), fold_host()) }
    }
    #[inline]
    pub(crate) unsafe fn copy_folding(&self, old: *mut c_void, new: *mut c_void) {
        unsafe { crate::fold::reovim_fold_copy_state(old, new, fold_host()) }
    }
    #[inline]
    pub(crate) unsafe fn init_folds(&self, w: *mut c_void) {
        unsafe { crate::fold::reovim_fold_init(w, fold_host()) }
    }
    #[inline]
    pub(crate) unsafe fn clear_folds(&self, w: *mut c_void) {
        unsafe { crate::fold::reovim_fold_clear(w, fold_host()) }
    }
    #[inline]
    pub(crate) unsafe fn clone_folds(&self, source: *mut c_void, target: *mut c_void) {
        unsafe { crate::fold::reovim_fold_clone(source.cast(), target.cast(), fold_host()) }
    }
    #[inline]
    pub(crate) unsafe fn update_all_folds(&self, w: *mut c_void) {
        unsafe {
            crate::fold::reovim_fold_update_all(w, &raw const super::reovim_fold_mutation_host)
        }
    }

    // --- Storage: Memline, Change, Undo, Updates ---
    #[inline]
    pub(crate) unsafe fn delete_first_line(&self) {
        unsafe {
            crate::storage::memline::reovim_ml_delete_current(1, 0, crate::host_tables::memline());
        }
    }
    #[inline]
    pub(crate) unsafe fn delete_buffer_line(&self, line: i32) {
        unsafe {
            crate::storage::memline::reovim_ml_delete_current(
                line,
                0,
                crate::host_tables::memline(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn deleted_lines(&self, count: i32) {
        unsafe {
            crate::storage::change::reovim_change_line_marks(
                1,
                count,
                true,
                &raw const super::reovim_storage_change_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn unchanged_buffer(&self, buffer: *mut c_void) {
        unsafe {
            crate::storage::change::reovim_change_unchanged(
                buffer,
                true,
                true,
                &raw const super::reovim_storage_change_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn unchanged_buffer_full(&self, buffer: *mut c_void, ff: bool, always: bool) {
        unsafe {
            crate::storage::change::reovim_change_unchanged(
                buffer,
                ff,
                always,
                &raw const super::reovim_storage_change_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn mark_buffer_changed(&self, buffer: *mut c_void) {
        unsafe { crate::storage::change::notify::reovim_change_modified(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn buffer_save_ff(&self, buffer: *mut c_void) {
        unsafe {
            crate::storage::change::reovim_change_save_format(
                buffer,
                &raw const super::reovim_storage_change_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn memline_setname(&self, buffer: *mut c_void) {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_set_name(
                buffer,
                (&raw const crate::storage::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn close_memline(&self, buffer: *mut c_void) {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_close(
                buffer,
                1,
                (&raw const crate::storage::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn memline_timestamp(&self, buffer: *mut c_void) {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_update_header(
                buffer,
                0,
                (&raw const crate::storage::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_preserve(&self, buffer: *mut c_void, sync: bool) {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_preserve(
                buffer,
                false,
                sync,
                (&raw const crate::storage::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn percent_swap_name(
        &self,
        dir: *mut u8,
        end: *mut u8,
        name: *const u8,
    ) -> *mut u8 {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_percent_name(
                dir,
                end,
                name,
                (&raw const crate::storage::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn file_in_directory(&self, fname: *mut u8, dname: *mut u8) -> *mut u8 {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_file_in_directory(
                fname,
                dname,
                (&raw const crate::storage::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn sync_undo(&self) {
        unsafe {
            crate::storage::undo::reovim_undo_sync(
                false,
                &raw const super::reovim_storage_undo_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_buffer_undo(&self, buffer: *mut c_void) {
        unsafe {
            crate::storage::undo::reovim_undo_clear_and_free(
                buffer,
                &raw const super::reovim_storage_undo_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_undo_unchanged(&self, buffer: *mut c_void) {
        unsafe {
            crate::storage::undo::reovim_undo_unchanged(
                buffer,
                &raw const super::reovim_storage_undo_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_undo_save_number(&self, buffer: *mut c_void) {
        unsafe {
            crate::storage::undo::reovim_undo_save_number(
                buffer,
                &raw const super::reovim_storage_undo_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_undo(&self, buffer: *mut c_void, hash: *mut u8) {
        unsafe {
            crate::storage::undo::file::reovim_undo_write_file(ptr::null(), false, buffer, hash)
        }
    }
    #[inline]
    pub(crate) unsafe fn notify_buffer_unload(&self, buffer: *mut c_void) {
        unsafe {
            crate::storage::updates::reovim_update_unload(
                buffer,
                false,
                &raw const super::reovim_storage_update_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn free_buffer_callbacks(&self, buffer: *mut c_void) {
        unsafe {
            crate::storage::updates::reovim_update_free(
                buffer,
                &raw const super::reovim_storage_update_host,
            )
        }
    }

    // --- Completion / Input / Normal mode / Motion ---
    #[inline]
    pub(crate) unsafe fn locked(&self) -> bool {
        unsafe { crate::completion::reovim_text_or_buf_locked(opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn text_locked(&self) -> bool {
        unsafe { crate::completion::reovim_text_locked(opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn compute_cmdrow(&self) {
        unsafe { crate::completion::reovim_compute_cmdrow(opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn current_buffer_locked(&self) -> bool {
        unsafe { crate::completion::reovim_curbuf_locked(opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn completion_fuzzy(&self, pattern: *mut u8) -> bool {
        unsafe { crate::completion::reovim_cmdline_fuzzy_complete(pattern, opt_host()) }
    }
    #[inline]
    pub(crate) unsafe fn text_or_buffer_locked(&self) -> bool {
        unsafe {
            crate::value::normal_mode::state::reovim_check_text_or_curbuf_locked(
                ptr::null_mut(),
                normal_host(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn identify(&self, first: i32, second: i32) {
        unsafe {
            crate::value::normal_mode::ident::reovim_do_nv_ident(first, second, normal_host())
        }
    }
    #[inline]
    pub(crate) unsafe fn find_identifier(&self, text: *mut *mut u8) -> usize {
        unsafe {
            crate::value::normal_mode::ident::reovim_find_ident_under_cursor(
                text,
                FIND_IDENT,
                ptr::null_mut(),
                normal_host(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn show_command_key(&self, key: i32) {
        unsafe {
            crate::value::normal_mode::showcmd::reovim_add_to_showcmd(key, normal_host());
        }
    }
    #[inline]
    pub(crate) unsafe fn real_state(&self) -> i32 {
        unsafe { crate::input::state::reovim_get_real_state((*normal_host()).input_state()) }
    }
    #[inline]
    pub(crate) unsafe fn read_key(&self) -> i32 {
        unsafe { crate::input::buffer::plain_vgetc() }
    }
    #[inline]
    pub(crate) unsafe fn buffer_read_key(&self) {
        unsafe {
            crate::input::buffer::reovim_vgetc(&raw const super::reovim_input_buffer_host);
        }
    }
    #[inline]
    pub(crate) unsafe fn list_poll(&self) {
        unsafe { crate::input::os::reovim_line_breakcheck(&raw const super::reovim_os_input_host) }
    }
    #[inline]
    pub(crate) unsafe fn cursor_down(&self, w: *mut c_void, n: i32) {
        unsafe {
            crate::input::edit::motion::reovim_cursor_down_inner(
                w,
                n,
                false,
                &raw const super::reovim_insert_motion_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cursor_up(&self, w: *mut c_void, n: i32) {
        unsafe {
            crate::input::edit::motion::reovim_cursor_up_inner(
                w,
                n,
                false,
                &raw const super::reovim_insert_motion_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn begin_start_line(&self) {
        unsafe {
            crate::input::edit::motion::reovim_beginline(
                1 | 2, // BL_SOL | BL_FIX
                &raw const super::reovim_insert_motion_host,
            )
        }
    }

    // --- Syntax, Regex, Extmark, Statusline, Command, ExEval, Runtime, Event, Search ---
    #[inline]
    pub(crate) unsafe fn reset_syntax(&self, w: *mut c_void) {
        unsafe { crate::syntax::reovim_reset_synblock(w, (*opt_host()).completion_syntax()) }
    }
    #[inline]
    pub(crate) unsafe fn clear_buffer_syntax(&self, buffer: *mut c_void) {
        unsafe {
            let syn = field::<crate::syntax::SynBlock>(buffer, super::BUF_SYNTAX);
            crate::syntax::reovim_syntax_clear(syn, (*opt_host()).completion_syntax())
        }
    }
    #[inline]
    pub(crate) unsafe fn regex_compile(&self, pattern: *mut u8) -> *mut c_void {
        unsafe {
            let magic = crate::options::reovim_magic_isset(opt_host());
            crate::regex::reovim_vim_regcomp(
                pattern,
                if magic { RE_MAGIC } else { 0 },
                &raw const super::reovim_regex_host,
            )
            .cast()
        }
    }
    #[inline]
    pub(crate) unsafe fn regex_execute(&self, matched: *mut c_void, name: *mut u8) -> bool {
        unsafe {
            crate::regex::reovim_vim_regexec_string(
                matched.cast(),
                name,
                0,
                false,
                &raw const super::reovim_regex_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn free_extmarks(&self, buffer: *mut c_void) {
        unsafe { crate::extmark::extmark_free_all(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn clear_click(&self, p: *mut c_void, n: usize) {
        unsafe {
            crate::statusline::reovim_stl_clear_click_defs(
                p.cast(),
                n,
                (*opt_host()).completion_status(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn build_title(
        &self,
        window: *mut c_void,
        output: *mut u8,
        size: usize,
        format: *mut u8,
        icon: bool,
        width: i32,
    ) {
        unsafe {
            crate::statusline::reovim_build_stl_str_hl(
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
                (*opt_host()).completion_status(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn command(&self, cmd: *const u8) {
        unsafe {
            crate::command::services::reovim_do_cmdline_cmd(
                cmd,
                &raw const super::reovim_ex_service_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_trailing_error(&self, argument: *mut u8) -> *mut u8 {
        unsafe {
            crate::command::services::reovim_ex_errmsg(
                c"E488: Trailing characters: %s".as_ptr().cast(),
                argument,
                &raw const super::reovim_ex_service_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cleanup_enter(&self, context: *mut c_void) {
        unsafe {
            crate::ex_eval::cleanup::reovim_enter_cleanup(
                context.cast(),
                &raw const super::reovim_ex_cleanup_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cleanup_leave(&self, context: *mut c_void) {
        unsafe {
            crate::ex_eval::cleanup::reovim_leave_cleanup(
                context.cast(),
                &raw const super::reovim_ex_cleanup_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn modeline_push(&self, line: i32) -> i32 {
        unsafe {
            crate::runtime::reovim_estack_push(
                ETYPE_MODELINE,
                c"modelines".as_ptr().cast_mut().cast(),
                line,
            );
            0
        }
    }
    #[inline]
    pub(crate) unsafe fn modeline_pop(&self, _length: i32) {
        unsafe { crate::runtime::reovim_estack_pop() }
    }
    #[inline]
    pub(crate) unsafe fn exit_editor(&self) {
        unsafe { crate::event::lifecycle::leave::getout(0) }
    }
    #[inline]
    pub(crate) unsafe fn job_running(&self, id: u64) -> bool {
        unsafe { crate::event::channel::reovim_channel_job_running_native(id) }
    }
    #[inline]
    pub(crate) unsafe fn find_path_pattern(
        &self,
        text: *mut u8,
        len: usize,
        first: bool,
        any: bool,
        count: i32,
    ) {
        unsafe {
            crate::search::patterns::path::reovim_find_pattern_in_path(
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
                (*normal_host()).path_search(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_user_id(&self) -> u64 {
        #[cfg(unix)]
        unsafe {
            super::getuid() as u64
        }
        #[cfg(not(unix))]
        {
            0
        }
    }
    #[inline]
    pub(crate) unsafe fn write_group_id(&self) -> u64 {
        #[cfg(unix)]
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
    pub(crate) unsafe fn free_string_option(&self, value: *mut u8) {
        unsafe { crate::options::strings::reovim_free_string_option(value) }
    }
    #[inline]
    pub(crate) unsafe fn write_bytes_native(&self, fd: i32, buf: *mut u8, len: usize) -> i32 {
        unsafe { crate::filesystem::descriptors::write_eintr(fd, buf, len) as i32 }
    }
    #[inline]
    pub(crate) unsafe fn delete_buffer_diff(&self, buffer: *mut c_void) {
        unsafe {
            crate::diff::reovim_diff_buf_delete(
                buffer,
                crate::diff::diff_tabs(),
                (&raw mut super::need_diff_redraw).cast(),
                super::UPDATE_VALID,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn show_api_error(&self, p: *mut c_void) {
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
    pub(crate) unsafe fn write_readonly_message(&self, cpoption: bool) -> *mut u8 {
        let s = if cpoption {
            c"is read-only (cannot override: \"W\" in 'cpoptions')"
        } else {
            c"is read-only (add ! to override)"
        };
        s.as_ptr().cast_mut().cast()
    }
    #[inline]
    pub(crate) unsafe fn write_error_text(&self, kind: i32) -> *const u8 {
        let s = match kind {
            0 => c"Interrupted",
            1 => c"E667: Fsync failed: %s",
            2 => c"E513: Write error, conversion failed (make 'fenc' empty to override)",
            _ => c"E514: Write error (file system full?)",
        };
        s.as_ptr().cast()
    }
    #[inline]
    pub(crate) unsafe fn write_event_error(&self, kind: i32) {
        unsafe {
            match kind {
                0 => {
                    let bt = load::<*const u8>(
                        *self.current_buf(),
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
    pub(crate) unsafe fn write_patch_error(&self, kind: i32) {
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
    pub(crate) unsafe fn write_conversion_error_line(&self, message: *mut u8, line: i32) {
        let text = format!(
            "E513: Write error, conversion failed in line {line} (make 'fenc' empty to override)"
        );
        unsafe {
            cstr_copy(message, 300, text.as_bytes());
        }
    }

    // --- Pass-2 collapsed callbacks ---
    #[inline]
    pub(crate) unsafe fn check_dict(&self, args: *const Value, idx: i32) -> i32 {
        unsafe { crate::value::typval_retired::entry_tv_check_for_nonnull_dict_arg(args, idx) }
    }
    #[inline]
    pub(crate) unsafe fn conceal_line(&self, w: *mut c_void, line: i32) -> bool {
        unsafe {
            crate::decoration::reovim_decor_conceal_line(
                w,
                line,
                false,
                &raw const super::reovim_decoration_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn vars_clear(&self, ht: *mut HashTable) {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_clear(
                ht,
                crate::host_tables::var_runtime(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn unref_var_dict(&self, dict: *mut Dict) {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_unref_dict(
                dict,
                crate::host_tables::var_runtime(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn destroy_grid(&self, handle: i32) {
        unsafe {
            crate::ui::retired::ui_call_grid_destroy(handle.into());
        }
    }
    #[inline]
    pub(crate) unsafe fn free_grid(&self, g: *mut c_void) {
        unsafe {
            crate::grid::controller::abi::reovim_grid_grid_free(
                g.cast(),
                crate::host_tables::grid(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn popup_flush(&self) {
        unsafe { crate::popupmenu::reovim_pum_ui_flush() }
    }
    #[inline]
    pub(crate) unsafe fn layout_error(&self, err: *mut c_void, kind: i32) {
        let text: &'static core::ffi::CStr = match kind {
            0 => c"E1159: Cannot split a window when closing the buffer",
            1 => c"E1312: Not allowed to change the window layout in this autocmd",
            2 => c"E242: Can't split a window while closing another",
            _ => c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits",
        };
        unsafe {
            let api_err = err.cast::<ApiError>();
            if (*api_err).kind == -1 {
                (*api_err).kind = 0; // kErrorTypeException
                (*api_err).message = crate::allocation::xstrdup(text.as_ptr().cast());
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn close_current_tab(&self) {
        unsafe {
            crate::command::navigation::reovim_ex_close_tab(
                1,
                &raw const super::reovim_ex_navigation_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_virttext(&self, p: *mut c_void) {
        unsafe {
            crate::decoration::reovim_clear_virttext(
                p.cast(),
                &raw const super::reovim_decoration_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn assign_grid(&self, g: *mut c_void) {
        unsafe {
            crate::grid::controller::abi::reovim_grid_grid_assign_handle(
                g.cast(),
                crate::host_tables::grid(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn init_vars(&self, d: *mut Dict, v: *mut c_void) {
        unsafe {
            crate::value::expression::evaluator::reovim_init_var_dict(
                crate::host_tables::evaluator(),
                d,
                v.cast(),
                1,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_matches(&self, p: *mut c_void) {
        unsafe {
            crate::matches::abi::reovim_match_clear_matches(p);
        }
    }
    #[inline]
    pub(crate) unsafe fn script_aborting(&self) -> bool {
        unsafe { crate::ex_eval::reovim_aborting(crate::host_tables::ex_exception()) }
    }
    #[inline]
    pub(crate) unsafe fn can_abandon(&self, b: *mut c_void, force: bool) -> bool {
        unsafe {
            crate::command::buffer_commands::reovim_cmd_can_abandon(
                b,
                force,
                &raw const super::reovim_buffer_command_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn dialog_changed(&self, b: *mut c_void) {
        unsafe {
            crate::command::buffer_commands::reovim_cmd_dialog_changed(
                b,
                false,
                &raw const super::reovim_buffer_command_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn get_event(&self, s: *mut c_void) -> *mut Dict {
        unsafe {
            crate::value::expression::evaluator::parser::reovim_get_v_event(
                crate::host_tables::evaluator(),
                s.cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn restore_event(&self, event: *mut Dict, s: *mut c_void) {
        unsafe {
            crate::value::expression::evaluator::parser::reovim_restore_v_event(
                crate::host_tables::evaluator(),
                event,
                s.cast(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn close_grid(&self, grid: i32) {
        unsafe {
            crate::ui::retired::ui_call_win_close(grid.into());
        }
    }
    #[inline]
    pub(crate) unsafe fn alloc_window_grid(&self, w: *mut c_void) {
        unsafe {
            crate::grid::controller::abi::reovim_grid_win_grid_alloc(w, crate::host_tables::grid());
        }
    }
    #[inline]
    pub(crate) unsafe fn status_redraw_all(&self) {
        unsafe { crate::screen::reovim_status_redraw_all(screen_host()) }
    }
    #[inline]
    pub(crate) unsafe fn edit_filename(&self, name: *const u8) -> i32 {
        unsafe {
            crate::command::file_edit::do_ecmd(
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
    pub(crate) unsafe fn buffer_empty(&self, b: *mut c_void) -> bool {
        unsafe {
            crate::storage::buffer::reovim_buffer_empty(b, crate::host_tables::storage_buffer())
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_in_use_error(&self, name: *mut u8) {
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
    pub(crate) unsafe fn edit_scratch(&self, number: i32) -> i32 {
        unsafe {
            crate::command::file_edit::do_ecmd(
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
    pub(crate) unsafe fn clear_keymap(&self, ga: *mut c_void) {
        unsafe {
            crate::input::digraph::reovim_keymap_ga_clear(ga.cast());
        }
    }
    #[inline]
    pub(crate) unsafe fn free_regex(&self, regex: *mut c_void) {
        unsafe {
            crate::regex::boundaries::reovim_regex_free_program(
                regex.cast(),
                &raw const super::reovim_regex_boundary_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn free_callback(&self, cb: *mut c_void) {
        unsafe {
            crate::value::expression::reovim_callback_free(
                (*opt_host()).completion_expression(),
                cb.cast(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_complete_callbacks(&self, cb: *mut c_void, count: i32) {
        unsafe {
            crate::input::complete::reovim_clear_cpt_callbacks(
                cb.cast(),
                count,
                &raw const super::reovim_complete_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_user_commands(&self, commands: *mut c_void) {
        unsafe { crate::completion::user_context::usercmd_retired::uc_clear(commands.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn clear_buffer_mappings(&self, buffer: *mut c_void, abbrev: bool) {
        unsafe {
            crate::input::mapping::reovim_map_clear_mode(
                buffer,
                0xff,
                true,
                abbrev,
                &raw const super::reovim_mapping_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn new_tab_command(&self) {
        unsafe {
            crate::command::navigation::reovim_ex_new_tab(
                &raw const super::reovim_ex_navigation_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn get_file(&self, number: i32, mark: i32, line: i32, force: i32) -> i32 {
        unsafe {
            crate::command::write_commands::reovim_write_getfile(
                number,
                ptr::null_mut(),
                ptr::null_mut(),
                mark != 0,
                line,
                force != 0,
                &raw const super::reovim_write_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn adjust_cleared_marks(&self, buffer: *mut c_void, count: i32) {
        unsafe {
            crate::value::marks::reovim_mark_adjust_buf(
                buffer,
                1,
                count,
                MAXLNUM,
                -count,
                false,
                0,
                2,
                crate::host_tables::mark(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn empty_edit(&self, force: i32, window: *mut c_void) -> i32 {
        unsafe {
            crate::command::file_edit::do_ecmd(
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
    pub(crate) unsafe fn in_indent(&self, extra: i32) -> bool {
        unsafe {
            crate::value::indent::reovim_inindent(
                extra,
                &raw const crate::value::indent::retired::reovim_indent_edit_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn read_comparison_file(
        &self,
        full: *mut u8,
        shortname: *mut u8,
        args: *mut c_void,
    ) -> i32 {
        unsafe {
            crate::fileio::read::readfile(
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
    pub(crate) unsafe fn buffer_poll(&self) {
        unsafe { crate::input::os::reovim_os_breakcheck(crate::host_tables::os_input()) }
    }
    #[inline]
    pub(crate) unsafe fn read_open_file(
        &self,
        full: *mut u8,
        name: *mut u8,
        args: *mut c_void,
        flags: i32,
        silent: bool,
    ) -> i32 {
        unsafe {
            crate::fileio::read::readfile(full, name, 0, 0, MAXLNUM, args.cast(), flags, silent)
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_parse_cino(&self, buffer: *mut c_void) {
        unsafe { crate::value::cindent::retired::native_parse_cino(buffer) }
    }
    #[inline]
    pub(crate) unsafe fn title_redrawing(&self) -> bool {
        unsafe {
            let scr = screen_host();
            crate::screen::reovim_redrawing((*scr).lazyredraw(), (*scr).do_redraw(), scr)
        }
    }
    #[inline]
    pub(crate) unsafe fn list_message_filtered(&self, name: *mut u8) -> bool {
        unsafe { crate::message::reovim_message_filtered(name, msg_host()) }
    }
    #[inline]
    pub(crate) unsafe fn sort_buffer_list(&self, buffers: *mut *mut c_void, count: usize) {
        if count <= 1 || buffers.is_null() {
            return;
        }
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
    pub(crate) unsafe fn close_terminal_dialog(&self, buffer: *mut c_void) -> bool {
        unsafe {
            crate::command::buffer_commands::reovim_cmd_close_terminal(
                buffer,
                &raw const super::reovim_buffer_command_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_fuzzy_match(&self, name: *mut u8, pattern: *mut u8) -> i32 {
        unsafe {
            crate::fuzzy::reovim_fuzzy_match_str(
                name,
                pattern,
                &raw const crate::fuzzy::retired::reovim_fuzzy_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn completion_fuzzy_strings(
        &self,
        matches: *mut c_void,
        strings: *mut *mut *mut u8,
        count: i32,
    ) {
        unsafe {
            crate::fuzzy::reovim_fuzzymatches_to_strmatches(
                matches.cast(),
                strings,
                count,
                false,
                &raw const crate::fuzzy::retired::reovim_fuzzy_host,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn sort_buffer_completions(&self, matches: *mut c_void, count: usize) {
        if count <= 1 || matches.is_null() {
            return;
        }
        #[repr(C)]
        struct Entry {
            buffer: *mut c_void,
            name: *mut u8,
        }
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
    pub(crate) unsafe fn copy_file_xattr(&self, name: *mut u8, backup: *mut u8) {
        #[cfg(target_os = "linux")]
        unsafe {
            crate::filesystem::attributes::os_copy_xattr(name, backup);
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (name, backup);
        }
    }
    #[inline]
    pub(crate) unsafe fn write_check_secure(&self) -> bool {
        unsafe {
            crate::command::write_commands::reovim_write_secure(&raw const super::reovim_write_host)
        }
    }
    #[inline]
    pub(crate) unsafe fn write_skip_file(
        &self,
        list: *mut u8,
        sfname: *mut u8,
        ffname: *mut u8,
    ) -> bool {
        let mut buf = [0u8; 4096];
        unsafe {
            super::reovim_file_pattern_host.matches_list(
                list,
                sfname,
                ffname,
                buf.as_mut_ptr(),
                buf.len(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_fsync(&self, fd: i32) -> i32 {
        unsafe { crate::filesystem::operations::os_fsync(fd) }
    }
    #[inline]
    pub(crate) unsafe fn write_character_convert(
        &self,
        encoding: *mut u8,
        temp: *mut u8,
        name: *mut u8,
    ) -> i32 {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_charconvert(
                c"utf-8".as_ptr().cast(),
                encoding,
                temp,
                name,
                crate::host_tables::var_runtime(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn write_should_abort(&self, retcode: i32) -> bool {
        unsafe { crate::ex_eval::reovim_should_abort(retcode, crate::host_tables::ex_exception()) }
    }
    #[inline]
    pub(crate) unsafe fn split_clear_message(&self) {
        unsafe {
            let m = msg_host();
            let rows = *self.rows();
            *(*m).message_row() = rows - 1;
            *(*m).column() = *(*m).ruler_column();
            crate::message::reovim_msg_clr_eos_force(m);
            crate::screen::reovim_comp_col(screen_host());
            *(*m).message_row() = rows - 1;
            *(*m).column() = 0;
        }
    }
    #[inline]
    pub(crate) unsafe fn default_fmark(&self) -> *mut c_void {
        static mut DEFAULT_FMARK: crate::value::abi_types::Mark = crate::value::abi_types::Mark {
            position: crate::value::mbyte::Position {
                line: 1,
                col: 0,
                extra: 0,
            },
            number: 0,
            timestamp: 0,
            view: crate::value::marks::View {
                top_offset: 0,
                skipcol: 0,
            },
            additional: ptr::null_mut(),
        };
        (&raw mut DEFAULT_FMARK).cast()
    }
    #[inline]
    pub(crate) unsafe fn emit_write_error(
        &self,
        kind: i32,
        num: *const u8,
        message: *mut u8,
        error: i32,
    ) {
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
    pub(crate) unsafe fn mkdir_backup_error(&self, failed: *mut u8, error: i32) {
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
    pub(crate) unsafe fn buffer_is_fifo(&self, name: *mut u8) -> bool {
        #[cfg(unix)]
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
    pub(crate) unsafe fn buffer_number_overflow(&self) {
        unsafe {
            let m = msg_host();
            crate::message::emsg(c"W14: Warning: List of file names overflow".as_ptr().cast());
            if *(*m).error_silent() == 0 && !*(*m).assert_fails() {
                crate::message::reovim_msg_delay(3001, true, m);
            }
        }
    }
}
