//! Buffer timestamp checks, FileChangedShell handling and reload decisions.
use super::{reload::ReloadHost, reovim_fileio_store_metadata, reovim_fileio_time_differs};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    autocmd::dispatch::reovim_autocmd_apply,
    environment::reovim_home_replace_save,
    filesystem::{Stat, reovim_os_fileinfo, reovim_os_isdir, reovim_os_path_exists},
    input::buffer::{reovim_stuff_empty, reovim_typebuf_typed},
    message,
    options::field,
    storage::{
        buffer,
        undo::{
            self, UndoHost,
            file::{FileHost, reovim_undo_write_file},
            metadata::reovim_undo_hash,
        },
    },
    text::length,
    ui,
    value::{
        expression::evaluator::{reovim_set_vim_var_string, vars::reovim_vars_get_string},
        window::{self, BufferRef},
    },
};
use core::{
    ffi::{CStr, c_void},
    mem::MaybeUninit,
    ptr,
};
unsafe extern "C" {
    static reovim_storage_buffer_host: buffer::Host;
    static reovim_storage_undo_host: UndoHost;
    static reovim_storage_undo_file_host: FileHost;
    fn snprintf(dst: *mut u8, n: usize, fmt: *const u8, ...) -> i32;
}
#[repr(C)]
struct TimestampHost {
    reload: *const ReloadHost,
    disabled: *const i32,
    checked: *mut bool,
    pending: *mut bool,
    warned: *mut bool,
    allbuf_lock: *mut i32,
    autoread: *const i32,
    ro_locked: usize,
    saving: usize,
    time: usize,
    nsec: usize,
    read_time: usize,
    read_nsec: usize,
    original_size: usize,
    event: i32,
    post_event: i32,
    reason_var: i32,
    choice_var: i32,
    normal_busy: i32,
    ext_messages: i32,
    warning_dialog: i32,
    translate: unsafe extern "C" fn(i32) -> *const u8,
}
static mut BUSY: bool = false;
#[derive(Copy, Clone, PartialEq)]
enum Reload {
    None,
    Normal,
    Detect,
}
#[derive(Copy, Clone)]
enum Reason {
    Deleted,
    Conflict,
    Changed,
    Mode,
    Time,
}
impl Reason {
    fn text(self) -> &'static CStr {
        match self {
            Self::Deleted => c"deleted",
            Self::Conflict => c"conflict",
            Self::Changed => c"changed",
            Self::Mode => c"mode",
            Self::Time => c"time",
        }
    }
}
impl TimestampHost {
    #[unsafe(export_name = "reovim_fileio_check_timestamps")]
    unsafe extern "C-unwind" fn check(&self, focus: i32) -> i32 {
        unsafe {
            if *self.disabled > 0 {
                return 0;
            }
            if focus != 0 && *self.checked {
                *self.pending = true;
                return 0;
            }
            let read = &*(*self.reload).read;
            let w = read.windows();
            let m = &*read.messages;
            let input = (*m.prompt_input).buffers;
            if !reovim_stuff_empty(input)
                || *m.global_busy != 0
                || reovim_typebuf_typed(input) == 0
                || *w.autocmd_busy
                || *field::<i32>(*w.current_buf, self.ro_locked) > 0
                || *self.allbuf_lock > 0
            {
                *self.pending = true;
                return 0;
            }
            *w.no_wait_return += 1;
            *self.checked = true;
            *self.warned = false;
            let mut did = 0;
            let mut b = *w.first_buffer;
            while !b.is_null() {
                if *field::<i32>(b, w.buf_windows) > 0 {
                    let mut saved = MaybeUninit::<BufferRef>::uninit();
                    buffer::reovim_buffer_reference(
                        saved.as_mut_ptr().cast(),
                        b,
                        &raw const reovim_storage_buffer_host,
                    );
                    let result = self.buffer(b);
                    did = did.max(result);
                    if result > 0 && !window::reovim_bufref_valid(saved.as_mut_ptr(), w) {
                        b = *w.first_buffer;
                    }
                }
                b = *field::<*mut c_void>(b, w.buffer_next);
            }
            *w.no_wait_return -= 1;
            *self.pending = false;
            if *m.wait_return && did == 2 {
                message::reovim_msg_puts(c"\n".as_ptr().cast(), m);
                ui::reovim_ui_flush(m.ui);
            }
            did
        }
    }
    // Return the selected reload and whether an error was displayed.
    unsafe fn warning(
        &self,
        b: *mut c_void,
        id: i32,
        help: Option<i32>,
        can_reload: bool,
    ) -> (Reload, bool) {
        unsafe {
            let read = &*(*self.reload).read;
            let w = read.windows();
            let m = &*read.messages;
            let name = reovim_home_replace_save(
                *field::<bool>(b, w.buffer_help),
                *field::<*mut u8>(b, w.buf_fname),
            );
            let msg = (self.translate)(id);
            let details = help.map_or(c"".as_ptr().cast(), |id| (self.translate)(id));
            let cap = length(name) + length(msg) + length(details) + 3;
            let out = reovim_xmalloc(cap, m.allocation).cast::<u8>();
            let n = snprintf(out, cap, msg, name);
            reovim_set_vim_var_string(m.evaluator, m.warning_index, out, n as isize);
            let append = |format: &CStr| {
                if *details != 0 {
                    snprintf(
                        out.add(n as usize),
                        cap - n as usize,
                        format.as_ptr().cast(),
                        details,
                    );
                }
            };
            let mut reload = Reload::None;
            let mut error = false;
            if can_reload {
                append(c"\n%s");
                reload = match message::reovim_do_dialog(
                    self.warning_dialog,
                    (self.translate)(8),
                    out,
                    (self.translate)(9),
                    1,
                    ptr::null(),
                    1,
                    m,
                ) {
                    2 => Reload::Normal,
                    3 => Reload::Detect,
                    _ => Reload::None,
                };
            } else if *m.state > self.normal_busy
                || (*m.state & m.command_mode) != 0
                || *self.warned
            {
                append(c"; %s");
                message::reovim_emsg(out, m);
                error = true;
            } else {
                if !*w.autocmd_busy {
                    message::reovim_msg_start(m);
                    message::reovim_msg_puts_hl(out, m.error_highlight, true, m);
                    if *details != 0 {
                        message::reovim_msg_puts_hl(details, m.warning_highlight, true, m);
                    }
                    message::reovim_msg_clr_eos(m);
                    message::reovim_msg_end(m);
                    if *m.error_silent == 0
                        && !*m.assert_fails
                        && !ui::reovim_ui_has(self.ext_messages, m.ui)
                    {
                        message::reovim_msg_delay(1004, true, m);
                        *w.redraw_cmdline = false;
                    }
                }
                *self.warned = true;
            }
            reovim_xfree(out.cast(), m.allocation);
            reovim_xfree(name.cast(), m.allocation);
            (reload, error)
        }
    }
    #[unsafe(export_name = "reovim_fileio_check_buffer_timestamp")]
    unsafe extern "C-unwind" fn buffer(&self, b: *mut c_void) -> i32 {
        unsafe {
            let reload_host = &*self.reload;
            let read = &*reload_host.read;
            let w = read.windows();
            let m = &*read.messages;
            let old_size = *field::<u64>(b, self.original_size);
            let old_mode = *field::<i32>(b, reload_host.mode);
            let mut saved = MaybeUninit::<BufferRef>::uninit();
            buffer::reovim_buffer_reference(
                saved.as_mut_ptr().cast(),
                b,
                &raw const reovim_storage_buffer_host,
            );
            let full = *field::<*mut u8>(b, w.buffer_full_name);
            if !(*field::<*mut c_void>(b, w.buf_terminal)).is_null()
                || full.is_null()
                || (*field::<*mut c_void>(b, w.buffer_memfile)).is_null()
                || !buffer::reovim_buffer_type(b, 1, &raw const reovim_storage_buffer_host)
                || *field::<bool>(b, self.saving)
                || BUSY
            {
                return 0;
            }
            let sec = field::<i64>(b, self.time);
            let ns = field::<i64>(b, self.nsec);
            let mode = field::<i32>(b, reload_host.mode);
            let size = field::<u64>(b, self.original_size);
            let flags = field::<i32>(b, w.buffer_flags);
            let prev = *sec;
            let mut stat = Stat::default();
            let mut exists = false;
            let slop = u64::from(cfg!(any(target_os = "linux", windows)));
            let changed = *flags & read.not_edited == 0 && prev != 0 && {
                exists = reovim_os_fileinfo(full, &mut stat);
                let (time, nsec) = stat.modified_time();
                !exists
                    || reovim_fileio_time_differs(time, nsec, prev, *ns, slop)
                    || stat.mode as i32 != old_mode
            };
            let mut result = 0;
            let mut reload = Reload::None;
            let mut warning = None;
            if changed {
                result = 1;
                if exists {
                    let (time, nsec) = stat.modified_time();
                    reovim_fileio_store_metadata(
                        sec, ns, size, mode, time, nsec, stat.size, stat.mode,
                    );
                } else {
                    *sec = -1;
                    *size = 0;
                    *mode = 0;
                }
                let name = *field::<*mut u8>(b, w.buf_fname);
                let auto = *field::<i32>(b, w.cleanup_b_p_ar);
                let changed =
                    || undo::reovim_undo_buffer_changed(b, &raw const reovim_storage_undo_host);
                if !reovim_os_isdir(name) {
                    if (if auto >= 0 { auto } else { *self.autoread }) != 0 && !changed() && exists
                    {
                        reload = Reload::Normal;
                    } else {
                        let reason = if !exists {
                            Reason::Deleted
                        } else if changed() {
                            Reason::Conflict
                        } else if old_size != *size || window::reovim_buf_contents_changed(b, w) {
                            Reason::Changed
                        } else if old_mode != *mode {
                            Reason::Mode
                        } else {
                            Reason::Time
                        };
                        let text = reason.text();
                        BUSY = true;
                        reovim_set_vim_var_string(
                            m.evaluator,
                            self.reason_var,
                            text.as_ptr().cast(),
                            text.to_bytes().len() as isize,
                        );
                        reovim_set_vim_var_string(
                            m.evaluator,
                            self.choice_var,
                            c"".as_ptr().cast(),
                            0,
                        );
                        *self.allbuf_lock += 1;
                        let event_name = *field::<*mut u8>(b, w.buf_fname);
                        let mut handled = reovim_autocmd_apply(
                            self.event,
                            event_name,
                            event_name,
                            false,
                            b,
                            read.dispatch,
                        );
                        *self.allbuf_lock -= 1;
                        BUSY = false;
                        if handled {
                            if !window::reovim_bufref_valid(saved.as_mut_ptr(), w) {
                                message::reovim_emsg((self.translate)(10), m);
                            }
                            match CStr::from_ptr(
                                reovim_vars_get_string(self.choice_var, m.vars).cast(),
                            )
                            .to_bytes()
                            {
                                b"reload" if !matches!(reason, Reason::Deleted) => {
                                    reload = Reload::Normal
                                }
                                b"edit" => reload = Reload::Detect,
                                b"ask" => handled = false,
                                _ => return 2,
                            }
                        }
                        if !handled {
                            match reason {
                                Reason::Deleted if prev != -1 => warning = Some((0, None, false)),
                                Reason::Conflict => warning = Some((1, Some(4), true)),
                                Reason::Changed => warning = Some((2, Some(5), true)),
                                Reason::Mode => warning = Some((3, Some(6), true)),
                                Reason::Time => {
                                    *field::<i64>(b, self.read_time) = *sec;
                                    *field::<i64>(b, self.read_nsec) = *ns;
                                }
                                Reason::Deleted => {}
                            }
                        }
                    }
                }
            } else if *flags & 0x10 != 0 && *flags & 0x20 == 0 && reovim_os_path_exists(full) {
                result = 1;
                *flags |= 0x20;
                warning = Some((7, None, true));
            }
            if let Some((id, help, ask)) = warning {
                let (choice, error) = self.warning(b, id, help, ask);
                reload = choice;
                if error {
                    result = 2;
                }
            }
            if reload != Reload::None {
                reload_host.reload(b, old_mode, reload == Reload::Detect);
                if window::reovim_bufref_valid(saved.as_mut_ptr(), w)
                    && *field::<i32>(b, w.buffer_undofile) != 0
                    && !(*field::<*mut u8>(b, w.buffer_full_name)).is_null()
                {
                    let mut hash = [0; 32];
                    reovim_undo_hash(b, hash.as_mut_ptr(), &raw const reovim_storage_undo_host);
                    reovim_undo_write_file(
                        ptr::null(),
                        false,
                        b,
                        hash.as_mut_ptr(),
                        &raw const reovim_storage_undo_file_host,
                    );
                }
            }
            if window::reovim_bufref_valid(saved.as_mut_ptr(), w) && result != 0 {
                let name = *field::<*mut u8>(b, w.buf_fname);
                reovim_autocmd_apply(self.post_event, name, name, false, b, read.dispatch);
            }
            result
        }
    }
}
