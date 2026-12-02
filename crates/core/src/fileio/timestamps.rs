//! Buffer timestamp checks, FileChangedShell handling and reload decisions.
use super::{reload, reovim_fileio_store_metadata, reovim_fileio_time_differs, retired};
use crate::ffi::libc_ext::snprintf;
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    autocmd::dispatch::reovim_autocmd_apply,
    environment::reovim_home_replace_save,
    filesystem::{Stat, reovim_os_fileinfo, reovim_os_isdir, reovim_os_path_exists},
    message,
    options::field,
    storage::{
        buffer,
        buffer_retired::reovim_storage_buffer_host,
        undo::{
            self, file::reovim_undo_write_file, metadata::reovim_undo_hash,
            retired::reovim_storage_undo_host,
        },
    },
    text::length,
    value::{
        expression::evaluator::reovim_set_vim_var_string,
        window::{self, BufferRef},
    },
};
use core::{
    ffi::{CStr, c_void},
    mem::MaybeUninit,
    ptr,
};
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
pub(super) unsafe extern "C-unwind" fn check(focus: i32) -> i32 {
    unsafe {
        if *retired::no_check_timestamps_ptr() > 0 {
            return 0;
        }
        if focus != 0 && *retired::did_check_timestamps_ptr() {
            *retired::need_check_timestamps_ptr() = true;
            return 0;
        }
        let read = retired::read_host();
        let w = read.windows();
        let m = &*read.messages();
        if !crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_empty()
            || *m.global_busy() != 0
            || crate::upcalls_l5_input::reovim_upcall_l5i_buf_typebuf_typed() == 0
            || *w.autocmd_busy()
            || *field::<i32>(*w.current_buf(), retired::ro_locked_offset()) > 0
            || *retired::allbuf_lock_ptr() > 0
        {
            *retired::need_check_timestamps_ptr() = true;
            return 0;
        }
        *w.no_wait_return() += 1;
        *retired::did_check_timestamps_ptr() = true;
        *retired::already_warned_ptr() = false;
        let mut did = 0;
        let mut b = *w.first_buffer();
        while !b.is_null() {
            if *field::<i32>(b, crate::value::window::BUF_WINDOWS) > 0 {
                let mut saved = MaybeUninit::<BufferRef>::uninit();
                buffer::reovim_buffer_reference(
                    saved.as_mut_ptr().cast(),
                    b,
                    ((&raw const reovim_storage_buffer_host).cast::<buffer::Host>()).cast(),
                );
                let result = buffer(b);
                did = did.max(result);
                if result > 0 && !window::reovim_bufref_valid(saved.as_mut_ptr(), w) {
                    b = *w.first_buffer();
                }
            }
            b = *field::<*mut c_void>(b, crate::value::window::BUFFER_NEXT);
        }
        *w.no_wait_return() -= 1;
        *retired::need_check_timestamps_ptr() = false;
        if *m.wait_return() && did == 2 {
            message::reovim_msg_puts(c"\n".as_ptr().cast(), m);
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        }
        did
    }
}
// Return the selected reload and whether an error was displayed.
unsafe fn warning(b: *mut c_void, id: i32, help: Option<i32>, can_reload: bool) -> (Reload, bool) {
    unsafe {
        let read = retired::read_host();
        let w = read.windows();
        let m = &*read.messages();
        let name = reovim_home_replace_save(
            *field::<bool>(b, crate::value::window::BUFFER_HELP),
            *field::<*mut u8>(b, crate::value::window::BUF_FNAME),
        );
        let msg = retired::file_timestamp_translation(id);
        let details = help.map_or(c"".as_ptr().cast(), |id| {
            retired::file_timestamp_translation(id)
        });
        let cap = length(name) + length(msg) + length(details) + 3;
        let out = reovim_xmalloc(cap, m.allocation()).cast::<u8>();
        let n = snprintf(out, cap, msg, name);
        reovim_set_vim_var_string(m.evaluator(), m.warning_index(), out, n as isize);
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
                retired::VIM_WARNING,
                retired::file_timestamp_translation(8),
                out,
                retired::file_timestamp_translation(9),
                1,
                ptr::null(),
                1,
                m,
            ) {
                2 => Reload::Normal,
                3 => Reload::Detect,
                _ => Reload::None,
            };
        } else if *m.state() > retired::MODE_NORMAL_BUSY
            || (*m.state() & m.command_mode()) != 0
            || *retired::already_warned_ptr()
        {
            append(c"; %s");
            message::reovim_emsg(out, m);
            error = true;
        } else {
            if !*w.autocmd_busy() {
                message::reovim_msg_start(m);
                message::reovim_msg_puts_hl(out, m.error_highlight(), true, m);
                if *details != 0 {
                    message::reovim_msg_puts_hl(details, m.warning_highlight(), true, m);
                }
                message::reovim_msg_clr_eos(m);
                message::reovim_msg_end(m);
                if *m.error_silent() == 0
                    && !*m.assert_fails()
                    && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(retired::K_UI_MESSAGES)
                {
                    message::reovim_msg_delay(1004, true, m);
                    *w.redraw_cmdline() = false;
                }
            }
            *retired::already_warned_ptr() = true;
        }
        reovim_xfree(out.cast(), m.allocation());
        reovim_xfree(name.cast(), m.allocation());
        (reload, error)
    }
}
pub(super) unsafe extern "C-unwind" fn buffer(b: *mut c_void) -> i32 {
    unsafe {
        let read = retired::read_host();
        let w = read.windows();
        let m = &*read.messages();
        let orig_size_off = crate::value::window::READ_MTIME_NS + 8;
        let orig_mode_off = retired::orig_mode_offset();
        let old_size = *field::<u64>(b, orig_size_off);
        let old_mode = *field::<i32>(b, orig_mode_off);
        let mut saved = MaybeUninit::<BufferRef>::uninit();
        buffer::reovim_buffer_reference(
            saved.as_mut_ptr().cast(),
            b,
            (&raw const reovim_storage_buffer_host).cast::<buffer::Host>(),
        );
        let full = *field::<*mut u8>(b, crate::value::window::BUFFER_FULL_NAME);
        if !(*field::<*mut c_void>(b, crate::value::window::BUF_TERMINAL)).is_null()
            || full.is_null()
            || (*field::<*mut c_void>(b, crate::value::window::BUFFER_MEMFILE)).is_null()
            || !buffer::reovim_buffer_type(
                b,
                1,
                (&raw const reovim_storage_buffer_host).cast::<buffer::Host>(),
            )
            || *field::<bool>(b, crate::value::window::BUFFER_SAVING)
            || BUSY
        {
            return 0;
        }
        let sec = field::<i64>(b, crate::value::window::BUFFER_MODIFIED_SECONDS);
        let ns = field::<i64>(b, crate::value::window::BUFFER_MODIFIED_NANOSECONDS);
        let mode = field::<i32>(b, orig_mode_off);
        let size = field::<u64>(b, orig_size_off);
        let flags = field::<i32>(b, crate::value::window::BUFFER_FLAGS);
        let prev = *sec;
        let mut stat = Stat::default();
        let mut exists = false;
        let slop = u64::from(cfg!(any(target_os = "linux", windows)));
        let changed = *flags & retired::BF_NOTEDITED == 0 && prev != 0 && {
            exists = reovim_os_fileinfo(full, &mut stat);
            let (time, nsec) = stat.modified_time();
            !exists
                || reovim_fileio_time_differs(time, nsec, prev, *ns, slop)
                || stat.mode as i32 != old_mode
        };
        let mut result = 0;
        let mut reload_kind = Reload::None;
        let mut warn = None;
        if changed {
            result = 1;
            if exists {
                let (time, nsec) = stat.modified_time();
                reovim_fileio_store_metadata(sec, ns, size, mode, time, nsec, stat.size, stat.mode);
            } else {
                *sec = -1;
                *size = 0;
                *mode = 0;
            }
            let name = *field::<*mut u8>(b, crate::value::window::BUF_FNAME);
            let auto = *field::<i32>(b, crate::value::window::CLEANUP_B_P_AR);
            let changed =
                || undo::reovim_undo_buffer_changed(b, &raw const reovim_storage_undo_host);
            if !reovim_os_isdir(name) {
                if (if auto >= 0 {
                    auto
                } else {
                    *retired::autoread_ptr()
                }) != 0
                    && !changed()
                    && exists
                {
                    reload_kind = Reload::Normal;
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
                        m.evaluator(),
                        retired::VV_FCS_REASON,
                        text.as_ptr().cast(),
                        text.to_bytes().len() as isize,
                    );
                    reovim_set_vim_var_string(
                        m.evaluator(),
                        retired::VV_FCS_CHOICE,
                        c"".as_ptr().cast(),
                        0,
                    );
                    *retired::allbuf_lock_ptr() += 1;
                    let event_name = *field::<*mut u8>(b, crate::value::window::BUF_FNAME);
                    let mut handled = reovim_autocmd_apply(
                        retired::EVENT_FILECHANGEDSHELL,
                        event_name,
                        event_name,
                        false,
                        b,
                        read.dispatch(),
                    );
                    *retired::allbuf_lock_ptr() -= 1;
                    BUSY = false;
                    if handled {
                        if !window::reovim_bufref_valid(saved.as_mut_ptr(), w) {
                            message::reovim_emsg(retired::file_timestamp_translation(10), m);
                        }
                        match CStr::from_ptr(
                            crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(
                                retired::VV_FCS_CHOICE,
                            )
                            .cast(),
                        )
                        .to_bytes()
                        {
                            b"reload" if !matches!(reason, Reason::Deleted) => {
                                reload_kind = Reload::Normal
                            }
                            b"edit" => reload_kind = Reload::Detect,
                            b"ask" => handled = false,
                            _ => return 2,
                        }
                    }
                    if !handled {
                        match reason {
                            Reason::Deleted if prev != -1 => warn = Some((0, None, false)),
                            Reason::Conflict => warn = Some((1, Some(4), true)),
                            Reason::Changed => warn = Some((2, Some(5), true)),
                            Reason::Mode => warn = Some((3, Some(6), true)),
                            Reason::Time => {
                                *field::<i64>(b, crate::value::window::READ_MTIME) = *sec;
                                *field::<i64>(b, crate::value::window::READ_MTIME_NS) = *ns;
                            }
                            Reason::Deleted => {}
                        }
                    }
                }
            }
        } else if *flags & 0x10 != 0 && *flags & 0x20 == 0 && reovim_os_path_exists(full) {
            result = 1;
            *flags |= 0x20;
            warn = Some((7, None, true));
        }
        if let Some((id, help, ask)) = warn {
            let (choice, error) = warning(b, id, help, ask);
            reload_kind = choice;
            if error {
                result = 2;
            }
        }
        if reload_kind != Reload::None {
            reload::reload(b, old_mode, reload_kind == Reload::Detect);
            if window::reovim_bufref_valid(saved.as_mut_ptr(), w)
                && *field::<i32>(b, crate::value::window::BUFFER_UNDOFILE) != 0
                && !(*field::<*mut u8>(b, crate::value::window::BUFFER_FULL_NAME)).is_null()
            {
                let mut hash = [0; 32];
                reovim_undo_hash(b, hash.as_mut_ptr(), &raw const reovim_storage_undo_host);
                reovim_undo_write_file(ptr::null(), false, b, hash.as_mut_ptr());
            }
        }
        if window::reovim_bufref_valid(saved.as_mut_ptr(), w) && result != 0 {
            let name = *field::<*mut u8>(b, crate::value::window::BUF_FNAME);
            reovim_autocmd_apply(
                retired::EVENT_FILECHANGEDSHELLPOST,
                name,
                name,
                false,
                b,
                read.dispatch(),
            );
        }
        result
    }
}
