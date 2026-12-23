//! Buffer timestamp checks, FileChangedShell handling and reload decisions.
use super::{reload, reovim_fileio_time_differs, retired, store_buffer_metadata};
use crate::{
    allocation::reovim_xfree,
    autocmd::dispatch::reovim_autocmd_apply,
    environment::reovim_home_replace_save,
    filesystem::{Stat, reovim_os_fileinfo, reovim_os_isdir, reovim_os_path_exists},
    message,
    storage::{
        buffer,
        undo::{self, file::reovim_undo_write_file, metadata::reovim_undo_hash},
    },
    value::window::{self, BufferRef},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

const fn empty_buffer_ref() -> BufferRef {
    BufferRef {
        buffer: ptr::null_mut(),
        number: 0,
        free_count: 0,
    }
}

static BUSY: AtomicBool = AtomicBool::new(false);
static ALREADY_WARNED: AtomicBool = AtomicBool::new(false);

/// Pure Safe Rust formatter substituting the first `%s` in a timestamp warning template
/// with `name`, returning a NUL-terminated `Vec<u8>`.
fn format_timestamp_warning(template: &[u8], name: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(template.len() + name.len() + 1);
    if let Some(pos) = template.windows(2).position(|w| w == b"%s") {
        out.extend_from_slice(&template[..pos]);
        out.extend_from_slice(name);
        out.extend_from_slice(&template[pos + 2..]);
    } else {
        out.extend_from_slice(template);
    }
    out.push(0);
    out
}

fn append_warning_details(buf: &mut Vec<u8>, sep: &[u8], details: &[u8]) {
    if details.is_empty() {
        return;
    }
    if buf.last() == Some(&0) {
        buf.pop();
    }
    buf.extend_from_slice(sep);
    buf.extend_from_slice(details);
    buf.push(0);
}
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
pub unsafe extern "C-unwind" fn check(focus: i32) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, buf};
    // SAFETY: Called on the editor main thread while buffer list globals are initialized.
    unsafe {
        if reovim_base::editor_globals::no_check_timestamps() > 0 {
            return 0;
        }
        if focus != 0 && reovim_base::editor_globals::did_check_timestamps() {
            reovim_base::editor_globals::set_need_check_timestamps(true);
            return 0;
        }
        if !crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_empty()
            || reovim_base::editor_globals::global_busy() != 0
            || crate::upcalls_l5_input::reovim_upcall_l5i_buf_typebuf_typed() == 0
            || (reovim_base::editor_globals::autocmd_busy() != 0)
            || LiveBuffer::from_raw(*crate::value::window::host::current_buf())
                .is_some_and(|lb| lb.read(buf::READ_LOCK) > 0)
            || reovim_base::editor_globals::allbuf_lock() > 0
        {
            reovim_base::editor_globals::set_need_check_timestamps(true);
            return 0;
        }
        reovim_base::editor_globals::adjust_no_wait_return(1);
        reovim_base::editor_globals::set_did_check_timestamps(true);
        ALREADY_WARNED.store(false, Ordering::Relaxed);
        let mut did = 0;
        let mut b = *crate::value::window::host::first_buffer();
        while let Some(live_b) = LiveBuffer::from_raw(b) {
            if live_b.read(buf::WINDOWS) > 0 {
                let mut saved = empty_buffer_ref();
                buffer::reovim_buffer_reference((&raw mut saved).cast(), b);
                let result = buffer(b);
                did = did.max(result);
                if result > 0 && !window::reovim_bufref_valid(&raw mut saved) {
                    b = *crate::value::window::host::first_buffer();
                }
            }
            b = LiveBuffer::from_raw(b).map_or(ptr::null_mut(), |lb| lb.read(buf::NEXT));
        }
        reovim_base::editor_globals::adjust_no_wait_return(-1);
        reovim_base::editor_globals::set_need_check_timestamps(false);
        if reovim_base::editor_globals::need_wait_return() && did == 2 {
            message::reovim_msg_puts(c"\n".as_ptr().cast());
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        }
        did
    }
}
// Return the selected reload and whether an error was displayed.
fn warning(
    live_b: reovim_base::typed_refs::LiveBuffer<'_>,
    msg: retired::TimestampMsg,
    help: Option<retired::TimestampMsg>,
    can_reload: bool,
) -> (Reload, bool) {
    use reovim_base::typed_refs::buf;
    let is_help = live_b.read(buf::HELP);
    let fname = live_b.read(buf::FNAME);
    // SAFETY: `LiveBuffer` guarantees a live `buf_T` on the editor main thread.
    unsafe {
        let name = reovim_home_replace_save(is_help, fname);
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        let msg_bytes = msg.as_cstr().to_bytes();
        let details_cstr = help.map_or(c"", retired::TimestampMsg::as_cstr);
        let details = details_cstr.as_ptr().cast::<u8>();
        let details_bytes = details_cstr.to_bytes();
        let mut out = format_timestamp_warning(msg_bytes, name_bytes);
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
            crate::message::host::warning_index(),
            out.as_ptr(),
            (out.len() - 1) as isize,
        );
        let mut reload = Reload::None;
        let mut error = false;
        if can_reload {
            append_warning_details(&mut out, b"\n", details_bytes);
            reload = match message::reovim_do_dialog(
                retired::VIM_WARNING,
                retired::TimestampMsg::DialogTitle.as_cstr().as_ptr().cast(),
                out.as_ptr(),
                retired::TimestampMsg::DialogButtons
                    .as_cstr()
                    .as_ptr()
                    .cast(),
                1,
                ptr::null(),
                1,
            ) {
                2 => Reload::Normal,
                3 => Reload::Detect,
                _ => Reload::None,
            };
        } else if *crate::message::host::state() > retired::MODE_NORMAL_BUSY
            || (*crate::message::host::state() & crate::message::host::command_mode()) != 0
            || ALREADY_WARNED.load(Ordering::Relaxed)
        {
            append_warning_details(&mut out, b"; ", details_bytes);
            message::reovim_emsg(out.as_ptr());
            error = true;
        } else {
            if !(reovim_base::editor_globals::autocmd_busy() != 0) {
                message::reovim_msg_start();
                message::reovim_msg_puts_hl(
                    out.as_ptr(),
                    crate::message::host::error_highlight(),
                    true,
                );
                if *details != 0 {
                    message::reovim_msg_puts_hl(
                        details,
                        crate::message::host::warning_highlight(),
                        true,
                    );
                }
                message::reovim_msg_clr_eos();
                message::reovim_msg_end();
                if reovim_base::editor_globals::emsg_silent() == 0
                    && !reovim_base::editor_globals::in_assert_fails()
                    && !crate::upcalls_l6_ui::reovim_upcall_l6u_has(retired::K_UI_MESSAGES)
                {
                    message::reovim_msg_delay(1004, true);
                    reovim_base::editor_globals::set_redraw_cmdline(false);
                }
            }
            ALREADY_WARNED.store(true, Ordering::Relaxed);
        }
        reovim_xfree(name.cast());
        (reload, error)
    }
}
pub unsafe extern "C-unwind" fn buffer(b: *mut c_void) -> i32 {
    use reovim_base::typed_refs::{LiveBufferMut, buf};
    // SAFETY: Caller passes a live `buf_T*` on the editor main thread.
    unsafe {
        let Some(mut live_b) = LiveBufferMut::from_raw(b) else {
            return 0;
        };
        let old_size = live_b.read(buf::ORIG_SIZE);
        let old_mode = live_b.read(buf::ORIG_MODE);
        let mut saved = empty_buffer_ref();
        buffer::reovim_buffer_reference((&raw mut saved).cast(), b);
        let full = live_b.read(buf::FULL_NAME);
        if !live_b.read(buf::TERMINAL).is_null()
            || full.is_null()
            || live_b.read(buf::MEMFILE).is_null()
            || !buffer::reovim_buffer_type(b, 1)
            || live_b.read(buf::SAVING)
            || BUSY.load(Ordering::Relaxed)
        {
            return 0;
        }
        let sec = live_b.field_ptr(buf::MTIME);
        let ns = live_b.field_ptr(buf::MTIME_NS);
        let mode = live_b.field_ptr(buf::ORIG_MODE);
        let size = live_b.field_ptr(buf::ORIG_SIZE);
        let flags = live_b.field_ptr(buf::FLAGS);
        let prev = *sec;
        let mut stat = Stat::default();
        let mut exists = false;
        let slop = u64::from(cfg!(any(target_os = "linux")));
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
                store_buffer_metadata(&mut live_b, time, nsec, stat.size, stat.mode);
            } else {
                live_b.write(buf::MTIME, -1);
                live_b.write(buf::ORIG_SIZE, 0);
                live_b.write(buf::ORIG_MODE, 0);
            }
            let name = live_b.read(buf::FNAME);
            let auto = live_b.read(buf::AUTOREAD);
            let changed = || undo::reovim_undo_buffer_changed(b);
            if !reovim_os_isdir(name) {
                if (if auto >= 0 {
                    auto
                } else {
                    i32::from(reovim_base::option_values::AUTOREAD.get())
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
                    } else if old_size != *size || window::reovim_buf_contents_changed(b) {
                        Reason::Changed
                    } else if old_mode != *mode {
                        Reason::Mode
                    } else {
                        Reason::Time
                    };
                    let text = reason.text();
                    BUSY.store(true, Ordering::Relaxed);
                    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
                        retired::VV_FCS_REASON,
                        text.as_ptr().cast(),
                        text.to_bytes().len() as isize,
                    );
                    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
                        retired::VV_FCS_CHOICE,
                        c"".as_ptr().cast(),
                        0,
                    );
                    reovim_base::editor_globals::set_allbuf_lock(
                        reovim_base::editor_globals::allbuf_lock() + 1,
                    );
                    let event_name = live_b.read(buf::FNAME);
                    let mut handled = reovim_autocmd_apply(
                        retired::EVENT_FILECHANGEDSHELL,
                        event_name,
                        event_name,
                        false,
                        b,
                    );
                    reovim_base::editor_globals::set_allbuf_lock(
                        reovim_base::editor_globals::allbuf_lock() - 1,
                    );
                    BUSY.store(false, Ordering::Relaxed);
                    if handled {
                        if !window::reovim_bufref_valid(&raw mut saved) {
                            message::reovim_emsg(
                                retired::TimestampMsg::BufferDeleted
                                    .as_cstr()
                                    .as_ptr()
                                    .cast(),
                            );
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
                        use retired::TimestampMsg as TM;
                        match reason {
                            Reason::Deleted if prev != -1 => {
                                warn = Some((TM::NoLongerAvailable, None, false));
                            }
                            Reason::Conflict => {
                                warn = Some((TM::ChangedBoth, Some(TM::HelpW12), true))
                            }
                            Reason::Changed => {
                                warn = Some((TM::ChangedFile, Some(TM::HelpW11), true))
                            }
                            Reason::Mode => warn = Some((TM::ChangedMode, Some(TM::HelpW16), true)),
                            Reason::Time => {
                                live_b.write(buf::MTIME_READ, *sec);
                                live_b.write(buf::MTIME_READ_NS, *ns);
                            }
                            Reason::Deleted => {}
                        }
                    }
                }
            }
        } else if *flags & 0x10 != 0 && *flags & 0x20 == 0 && reovim_os_path_exists(full) {
            result = 1;
            *flags |= 0x20;
            warn = Some((retired::TimestampMsg::CreatedAfter, None, true));
        }
        if let Some((id, help, ask)) = warn {
            let (choice, error) = warning(live_b.as_ref(), id, help, ask);
            reload_kind = choice;
            if error {
                result = 2;
            }
        }
        if reload_kind != Reload::None {
            reload::reload(b, old_mode, reload_kind == Reload::Detect);
            if window::reovim_bufref_valid(&raw mut saved)
                && live_b.read(buf::UNDOFILE) != 0
                && !live_b.read(buf::FULL_NAME).is_null()
            {
                let mut hash = [0; 32];
                reovim_undo_hash(b, hash.as_mut_ptr());
                reovim_undo_write_file(ptr::null(), false, b, hash.as_mut_ptr());
            }
        }
        if window::reovim_bufref_valid(&raw mut saved) && result != 0 {
            let name = live_b.read(buf::FNAME);
            reovim_autocmd_apply(retired::EVENT_FILECHANGEDSHELLPOST, name, name, false, b);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::{append_warning_details, format_timestamp_warning};

    #[test]
    fn timestamp_warning_formats_name_and_appends_details() {
        let mut msg = format_timestamp_warning(b"W11: File \"%s\" changed", b"~/foo.rs");
        assert_eq!(msg, b"W11: File \"~/foo.rs\" changed\0");
        append_warning_details(&mut msg, b"\n", b"See \":help W11\"");
        assert_eq!(msg, b"W11: File \"~/foo.rs\" changed\nSee \":help W11\"\0");

        let mut no_placeholder = format_timestamp_warning(b"E246: deleted", b"ignored");
        assert_eq!(no_placeholder, b"E246: deleted\0");
        append_warning_details(&mut no_placeholder, b"; ", b"");
        assert_eq!(no_placeholder, b"E246: deleted\0");
    }
}
