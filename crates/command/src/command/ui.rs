//! Ex UI connection, Lua command dispatch and tab-list controllers.
use super::{ex_docmd_retired::ui_native as native, ranges::Exarg};
use crate::upcalls_l6_api::reovim_upcall_l6a_api_clear_error as api_clear_error;
use crate::{
    decoration::ApiError, environment::access::os_getenv_noalloc, event::lifecycle::leave::getout,
    message::msg_putchar, upcalls_l5_input::reovim_upcall_l5i_os_breakcheck as os_breakcheck,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

fn write_tab_title(out: &mut [u8], count: i32) -> usize {
    if out.is_empty() {
        return 0;
    }
    let mut buf = [0u8; 32];
    let prefix = b"Tab page ";
    buf[..prefix.len()].copy_from_slice(prefix);
    let mut len = prefix.len();
    let neg = count < 0;
    let mut mag = count.unsigned_abs();
    let mut digits = [0u8; 16];
    let mut dpos = digits.len();
    loop {
        dpos -= 1;
        digits[dpos] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if neg {
        buf[len] = b'-';
        len += 1;
    }
    let dslice = &digits[dpos..];
    buf[len..len + dslice.len()].copy_from_slice(dslice);
    len += dslice.len();
    let n = len.min(out.len() - 1);
    out[..n].copy_from_slice(&buf[..n]);
    out[n] = 0;
    n
}

fn bytes_contains(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn tab_window_marker(is_current: bool, is_last: bool) -> u8 {
    if is_current {
        b'>'
    } else if is_last {
        b'#'
    } else {
        b' '
    }
}

fn tab_buffer_marker(is_changed: bool) -> u8 {
    if is_changed { b'+' } else { b' ' }
}

fn cquit_exit_status(addr_count: i32, line2: i32, default_status: i32) -> i32 {
    if addr_count > 0 {
        line2
    } else {
        default_status
    }
}
use native::id;
fn empty_error() -> ApiError {
    ApiError {
        kind: -1,
        message: ptr::null_mut(),
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_detach(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if !e.is_null() && (*e).forceit != 0 {
            super::ex_docmd_retired::reovim_ui_command_error(
                0,
                c"bang (!) not supported yet".as_ptr().cast(),
            );
            return;
        }
        if reovim_base::editor_globals::current_ui() == 0 {
            super::ex_docmd_retired::reovim_ui_command_error(0, c"UI not attached".as_ptr().cast());
            return;
        }
        let channel = super::ex_docmd_retired::reovim_channel_find_native(
            reovim_base::editor_globals::current_ui(),
        );
        if channel.is_null() {
            super::ex_docmd_retired::reovim_ui_command_error(1, ptr::null());
            return;
        }
        let channel_id = *channel.cast::<u64>();
        let mut error = empty_error();
        native::detach(channel_id, true, &mut error);
        api_clear_error((&mut error as *mut ApiError).cast());
        let mut error = empty_error();
        super::ex_docmd_retired::reovim_api_direct_remote_ui_disconnect(
            channel_id, &mut error, true,
        );
        if error.kind != -1 {
            super::ex_docmd_retired::reovim_ui_command_error(0, error.message);
            api_clear_error((&mut error as *mut ApiError).cast());
            return;
        }
        let mut message = ptr::null();
        let closed =
            super::ex_docmd_retired::reovim_channel_close_native(channel_id, id(0), &mut message);
        if !closed && !message.is_null() {
            super::ex_docmd_retired::reovim_ui_command_error(0, message);
            return;
        }
        if cfg!(windows) {
            super::ex_docmd_retired::reovim_ui_command_console();
        }
        super::ex_docmd_retired::reovim_ui_command_log(channel_id);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_connect(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let stop = (*e).forceit != 0 && super::ex_docmd_retired::ui_active() == 1;
        let mut error = empty_error();
        super::ex_docmd_retired::reovim_api_direct_remote_ui_connect(
            reovim_base::editor_globals::current_ui(),
            (*e).arg,
            &mut error,
        );
        if error.kind != -1 {
            super::ex_docmd_retired::reovim_ui_command_error(0, error.message);
            api_clear_error((&mut error as *mut ApiError).cast());
            return;
        }
        reovim_ex_detach(ptr::null_mut());
        if stop {
            reovim_base::editor_globals::set_exiting(true);
            getout(0);
        }
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_checkhealth(e: *mut Exarg) {
    // SAFETY: `e` is a valid Exarg; `native::runtimepath()` and `runtime` (when non-null) are NUL-terminated.
    unsafe {
        let mut error = empty_error();
        let mut mods = [0u8; 1024];
        let mut len = 0;
        if *native::modifier_tab() > 0 || *native::modifier_split() != 0 {
            let mut multi = false;
            len = super::ex_docmd_retired::add_win_cmd_modifiers(
                mods.as_mut_ptr(),
                native::modifiers(),
                &mut multi,
            );
            assert!(len < mods.len());
        }
        super::ex_docmd_retired::reovim_ui_command_lua(0, mods.as_ptr(), len, (*e).arg, &mut error);
        if error.kind == -1 {
            return;
        }
        let runtime = os_getenv_noalloc(c"VIMRUNTIME".as_ptr().cast());
        if runtime.is_null() {
            super::ex_docmd_retired::reovim_ui_command_error(2, ptr::null());
        } else {
            let rtp_bytes = CStr::from_ptr((*native::runtimepath()).cast()).to_bytes();
            let runtime_bytes = CStr::from_ptr(runtime.cast()).to_bytes();
            super::ex_docmd_retired::reovim_ui_command_error(
                if bytes_contains(rtp_bytes, runtime_bytes) {
                    3
                } else {
                    4
                },
                runtime,
            );
        }
        super::ex_docmd_retired::reovim_ui_command_error(5, error.message);
        api_clear_error((&mut error as *mut ApiError).cast());
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_lsp(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let mut error = empty_error();
        super::ex_docmd_retired::reovim_ui_command_lua(1, ptr::null(), 0, (*e).arg, &mut error);
        if error.kind != -1 {
            super::ex_docmd_retired::reovim_ui_command_error(6, error.message);
        }
        api_clear_error((&mut error as *mut ApiError).cast());
    }
}
pub(crate) extern "C" fn reovim_ex_nogui(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        (*e).errmsg = super::filename::filename_error_text(16).cast_mut();
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_cquit(e: *mut Exarg) -> ! {
    // SAFETY: `e` is a valid Exarg; `ui_call_error_exit` and `getout` are live host callbacks.
    unsafe {
        let status = cquit_exit_status((*e).addr_count, (*e).line2, id(1));
        super::ex_docmd_retired::ui_call_error_exit(i64::from(status));
        getout(status)
    }
}
/// # Safety
/// Tab/window traversal re-reads live Native next pointers and message globals across callbacks.
pub extern "C-unwind" fn reovim_ex_tabs() {
    // SAFETY: Tab/window linked lists and `filename_native::io()` (`IO_SIZE` bytes) are valid live globals.
    unsafe {
        let mut count = 1;
        native::kind(c"list_cmd".as_ptr().cast());
        super::ex_docmd_retired::msg_start();
        reovim_base::editor_globals::set_msg_scroll(1);
        let last = if crate::command::ex_docmd_retired::valid_tabpage(*native::last_tab()) {
            reovim_state::typed_refs::TabpageRef::from_raw_unchecked(*native::last_tab())
                .read(reovim_state::typed_refs::tab::CURRENT)
        } else {
            ptr::null_mut()
        };
        let mut tab = *super::ranges::first_tab();
        while !tab.is_null() {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            if reovim_base::editor_globals::msg_col() > 0 {
                msg_putchar(10);
            }
            let io_buf = core::slice::from_raw_parts_mut(
                crate::command::ex_docmd_retired::filename_native::io(),
                crate::command::ex_docmd_retired::filename_native::IO_SIZE,
            );
            write_tab_title(io_buf, count);
            count += 1;
            super::ex_docmd_retired::msg_outtrans(
                crate::command::ex_docmd_retired::filename_native::io(),
                id(2),
                false,
            );
            os_breakcheck();
            let mut w = if tab == *super::ranges::tab() {
                *super::ranges::first_window()
            } else {
                reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                    .read(reovim_state::typed_refs::tab::FIRST)
            };
            while !w.is_null() {
                if reovim_base::editor_globals::got_int() {
                    break;
                }
                let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
                if !win_ref.read(reovim_state::typed_refs::win::FOCUSABLE)
                    || win_ref.read(reovim_state::typed_refs::win::HIDE)
                {
                    w = win_ref.read(reovim_state::typed_refs::win::NEXT);
                    continue;
                }
                msg_putchar(10);
                msg_putchar(i32::from(tab_window_marker(
                    w == *super::ranges::window(),
                    w == last,
                )));
                msg_putchar(32);
                let b = win_ref.read(reovim_state::typed_refs::win::BUFFER);
                msg_putchar(i32::from(tab_buffer_marker(
                    super::ex_cmds_retired::bufIsChanged(b),
                )));
                msg_putchar(32);
                let special = super::ex_cmds_retired::buf_spname(b);
                if !special.is_null() {
                    let special = super::ex_cmds_retired::buf_spname(b);
                    crate::text::reovim_text_strlcpy(
                        crate::command::ex_docmd_retired::filename_native::io(),
                        special,
                        crate::command::ex_docmd_retired::filename_native::IO_SIZE,
                    );
                } else {
                    native::home_replace(
                        b,
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                            .read(reovim_state::typed_refs::buf::FNAME)
                            .cast_const(),
                        crate::command::ex_docmd_retired::filename_native::io(),
                        crate::command::ex_docmd_retired::filename_native::IO_SIZE,
                        true,
                    );
                }
                super::ex_docmd_retired::msg_outtrans(
                    crate::command::ex_docmd_retired::filename_native::io(),
                    0,
                    false,
                );
                os_breakcheck();
                w = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::NEXT);
            }
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::NEXT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_tab_title_formats_positive_zero_negative_and_truncates() {
        let mut buf = [0xAAu8; 32];
        let n = write_tab_title(&mut buf, 1);
        assert_eq!(&buf[..n], b"Tab page 1");
        assert_eq!(buf[n], 0);

        let n = write_tab_title(&mut buf, 42);
        assert_eq!(&buf[..n], b"Tab page 42");
        assert_eq!(buf[n], 0);

        let n = write_tab_title(&mut buf, 0);
        assert_eq!(&buf[..n], b"Tab page 0");
        assert_eq!(buf[n], 0);

        let n = write_tab_title(&mut buf, -7);
        assert_eq!(&buf[..n], b"Tab page -7");
        assert_eq!(buf[n], 0);

        let mut small = [0xAAu8; 6];
        let n = write_tab_title(&mut small, 99);
        assert_eq!(n, 5);
        assert_eq!(&small, b"Tab p\0");

        let mut tiny = [0xAAu8; 1];
        assert_eq!(write_tab_title(&mut tiny, 1), 0);
        assert_eq!(tiny[0], 0);

        let mut empty = [];
        assert_eq!(write_tab_title(&mut empty, 1), 0);
    }

    #[test]
    fn bytes_contains_matches_c_strstr_semantics() {
        assert!(bytes_contains(
            b"/usr/share/nvim/runtime,/etc",
            b"/usr/share/nvim/runtime"
        ));
        assert!(!bytes_contains(b"/etc,/opt", b"/usr/share/nvim/runtime"));
        assert!(bytes_contains(b"abc", b""));
        assert!(bytes_contains(b"", b""));
        assert!(!bytes_contains(b"ab", b"abc"));
    }

    #[test]
    fn tab_markers_and_cquit_status_match_neovim_rules() {
        assert_eq!(tab_window_marker(true, true), b'>');
        assert_eq!(tab_window_marker(true, false), b'>');
        assert_eq!(tab_window_marker(false, true), b'#');
        assert_eq!(tab_window_marker(false, false), b' ');
        assert_eq!(tab_buffer_marker(true), b'+');
        assert_eq!(tab_buffer_marker(false), b' ');
        assert_eq!(cquit_exit_status(1, 5, 1), 5);
        assert_eq!(cquit_exit_status(0, 5, 1), 1);
    }
}
