//! Ex UI connection, Lua command dispatch and tab-list controllers.
use super::{
    ex_docmd_retired::{UiCommandError, ui_native as native},
    ranges::Exarg,
};
use crate::script::api_own::clear_error as api_clear_error;
use crate::upcalls_ui::reovim_upcall_l6u_active as ui_active;
use crate::{
    decoration::ApiError, environment::access::getenv_bytes, message::msg_putchar,
    upcalls_edit::reovim_upcall_l5i_os_breakcheck as os_breakcheck,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::arena::TabpageId;
use reovim_base::typed_refs::BufferText;
use reovim_features::ex_command::ExCommand;
use std::ffi::CString;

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
pub(crate) fn reovim_ex_detach(e: &mut ExCommand<'_>) {
    if e.forceit != 0 {
        super::ex_docmd_retired::reovim_ui_command_error(UiCommandError::RawMessage(
            c"bang (!) not supported yet",
        ));
        return;
    }
    detach_current_ui();
}
fn detach_current_ui() {
    // SAFETY: Main-thread UI and channel state are initialized.
    unsafe {
        if reovim_base::editor_globals::current_ui() == 0 {
            super::ex_docmd_retired::reovim_ui_command_error(UiCommandError::RawMessage(
                c"UI not attached",
            ));
            return;
        }
        let channel_id = reovim_base::editor_globals::current_ui();
        if crate::event::channel::facts(channel_id).is_none() {
            super::ex_docmd_retired::reovim_ui_command_error(UiCommandError::InvalidChannel);
            return;
        }
        let mut error = empty_error();
        native::detach(channel_id, true, &mut error);
        api_clear_error(&mut error);
        let mut error = empty_error();
        super::ex_docmd_retired::reovim_api_direct_remote_ui_disconnect(
            channel_id,
            Some(&mut error),
            true,
        );
        if error.kind != -1 {
            let msg = if error.message.is_null() {
                c""
            } else {
                CStr::from_ptr(error.message.cast())
            };
            super::ex_docmd_retired::reovim_ui_command_error(UiCommandError::RawMessage(msg));
            api_clear_error(&mut error);
            return;
        }
        if let Err(message) =
            super::ex_docmd_retired::reovim_channel_close_native(channel_id, id(0))
        {
            super::ex_docmd_retired::reovim_ui_command_error(UiCommandError::RawMessage(message));
            return;
        }
        if cfg!(windows) {
            super::ex_docmd_retired::reovim_ui_command_console();
        }
        super::ex_docmd_retired::reovim_ui_command_log(channel_id);
    }
}
pub(crate) fn reovim_ex_connect(e: &mut ExCommand<'_>) {
    let stop = e.forceit != 0 && ui_active() == 1;
    let mut error = empty_error();
    // SAFETY: The argument is NUL-terminated, `error` is writable, and its message is freed once.
    let failed = unsafe {
        super::ex_docmd_retired::reovim_api_direct_remote_ui_connect(
            reovim_base::editor_globals::current_ui(),
            e.arg_start(),
            &mut error,
        );
        let failed = error.kind != -1;
        if failed {
            let msg = if error.message.is_null() {
                c""
            } else {
                CStr::from_ptr(error.message.cast())
            };
            super::ex_docmd_retired::reovim_ui_command_error(UiCommandError::RawMessage(msg));
            api_clear_error(&mut error);
        }
        failed
    };
    if failed {
        return;
    }
    detach_current_ui();
    if stop {
        reovim_base::editor_globals::set_exiting(true);
        super::lifecycle::exit_editor(0);
    }
}
pub(crate) fn reovim_ex_checkhealth(e: &mut ExCommand<'_>) {
    let mut mods = [0u8; 1024];
    let mut len = 0;
    if native::modifier_tab() > 0 || native::modifier_split() != 0 {
        let mut multi = false;
        len = super::ex_docmd_retired::add_current_win_cmd_modifiers(&mut mods, &mut multi);
        assert!(len < mods.len());
    }
    let Err(msg) = super::ex_docmd_retired::reovim_ui_command_lua(0, &mods[..len], e.arg_cstr())
    else {
        return;
    };
    let runtime = getenv_bytes(c"VIMRUNTIME").and_then(|value| CString::new(value).ok());
    super::ex_docmd_retired::reovim_ui_command_error(match runtime.as_deref() {
        None => UiCommandError::MissingVimruntime,
        Some(runtime) => {
            let rtp = reovim_base::option_values::RUNTIMEPATH.read();
            if bytes_contains(rtp.to_bytes(), runtime.to_bytes()) {
                UiCommandError::InvalidVimruntime(runtime)
            } else {
                UiCommandError::InvalidRuntimepath
            }
        }
    });
    super::ex_docmd_retired::reovim_ui_command_error(UiCommandError::MultilineEmsg(msg.as_deref()));
}
pub(crate) fn reovim_ex_lsp(e: &mut ExCommand<'_>) {
    if let Err(msg) = super::ex_docmd_retired::reovim_ui_command_lua(1, &[], e.arg_cstr()) {
        super::ex_docmd_retired::reovim_ui_command_error(UiCommandError::LuaError(
            msg.as_deref().unwrap_or(c""),
        ));
    }
}
pub(crate) fn reovim_ex_nogui(e: &mut ExCommand<'_>) {
    e.set_error(super::filename::filename_error_cstr(16));
}
pub(crate) fn reovim_ex_cquit(e: &mut ExCommand<'_>) {
    let status = cquit_exit_status(e.addr_count, e.line2, id(1));
    crate::upcalls_ui::reovim_upcall_l6u_c_error_exit(i64::from(status));
    super::lifecycle::exit_editor(status)
}
/// # Safety
/// Tab/window traversal re-reads live Native next pointers and message globals across callbacks.
pub extern "C-unwind" fn reovim_ex_tabs() {
    native::kind(reovim_base::message_kind::MessageKind::ListCmd);
    super::ex_docmd_retired::msg_start();
    reovim_base::editor_globals::set_msg_scroll(1);
    let last = reovim_base::tabpage_store::last_used()
        .filter(|tab| tab.slot().is_some())
        .and_then(|tab| tab.current_win())
        .map_or(ptr::null_mut(), |win| win.as_ptr());
    // The more prompt runs autocommands, which can close windows and tab pages. After a tab page that
    // is gone comes the next one that is left.
    let listed: Vec<_> = TabpageId::all().collect();
    let mut last_tab = None;
    let tabs = core::iter::from_fn(|| {
        last_tab = match last_tab {
            None => listed.first().copied(),
            Some(tab) if TabpageId::is_live(tab) => tab.next(),
            Some(tab) => {
                let mut later = listed.iter().copied().skip_while(|other| *other != tab);
                later.find(|later| later.is_live())
            }
        };
        last_tab
    });
    for (count, tab) in (1..).zip(tabs) {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        if reovim_base::editor_globals::msg_col() > 0 {
            msg_putchar(10);
        }
        let mut title = [0; 64];
        write_tab_title(&mut title, count);
        crate::message::msg_outtrans_bytes(
            core::ffi::CStr::from_bytes_until_nul(&title)
                .unwrap_or(c"")
                .to_bytes(),
            id(2),
            false,
        );
        os_breakcheck();
        if !tab.is_live() {
            continue;
        }
        // What a window has is taken before anything of it is shown.
        let handles: Vec<i32> = tab.windows().map(|win| win.handle()).collect();
        for handle in handles {
            if reovim_base::editor_globals::got_int() || !tab.is_live() {
                break;
            }
            let Some(win_ref) = tab.windows().find(|win| win.handle() == handle) else {
                continue;
            };
            let w = win_ref.as_ptr();
            if !win_ref.is_focusable() || win_ref.is_hidden() {
                continue;
            }
            let marker = tab_window_marker(w == super::ranges::cur_window(), w == last);
            let b = win_ref.read(reovim_state::typed_refs::win::BUFFER);
            let changed = tab_buffer_marker(super::ex_cmds_retired::bufIsChanged(b.as_ptr()));
            let name = reovim_base::typed_refs::LiveBuffer::find(b.as_ptr())
                .map_or_else(CString::default, |buffer| {
                    crate::value::window::displayed_buffer_name(buffer, BufferText::Shown)
                });
            msg_putchar(10);
            msg_putchar(i32::from(marker));
            msg_putchar(32);
            msg_putchar(i32::from(changed));
            msg_putchar(32);
            crate::message::msg_outtrans_bytes(name.to_bytes(), 0, false);
            os_breakcheck();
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
