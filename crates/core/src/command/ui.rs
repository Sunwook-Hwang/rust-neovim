//! Ex UI connection, Lua command dispatch and tab-list controllers.
use super::{
    ex_docmd_retired::ui_native as native,
    ranges::{Exarg, read},
};
use crate::{
    api::helpers::api_clear_error, decoration::ApiError, environment::access::os_getenv_noalloc,
    event::lifecycle::leave::getout, input::os::os_breakcheck, message::msg_putchar,
};
use core::{ffi::c_void, ptr};
unsafe fn write_tab_title(out: *mut u8, size: usize, count: i32) {
    unsafe {
        if size == 0 {
            return;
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
        let n = len.min(size - 1);
        ptr::copy_nonoverlapping(buf.as_ptr(), out, n);
        *out.add(n) = 0;
    }
}
unsafe fn id(i: usize) -> i32 {
    unsafe { *native::ids().add(i) }
}
unsafe fn slot<T>(p: *mut c_void, i: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(*native::offsets().add(i)).cast() }
}
fn empty_error() -> ApiError {
    ApiError {
        kind: -1,
        message: ptr::null_mut(),
    }
}
/// # Safety
/// Native UI/channel services own references; channel ID is reread after each detach callback as in C.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_detach(e: *mut Exarg) {
    unsafe {
        if !e.is_null() && (*e).forceit != 0 {
            super::ex_docmd_retired::reovim_ui_command_error(
                0,
                c"bang (!) not supported yet".as_ptr().cast(),
            );
            return;
        }
        if *native::current_ui() == 0 {
            super::ex_docmd_retired::reovim_ui_command_error(0, c"UI not attached".as_ptr().cast());
            return;
        }
        let channel = super::ex_docmd_retired::reovim_channel_find_native(*native::current_ui());
        if channel.is_null() {
            super::ex_docmd_retired::reovim_ui_command_error(1, ptr::null());
            return;
        }
        let mut error = empty_error();
        native::detach(*slot::<u64>(channel, 0), true, &mut error);
        api_clear_error((&mut error as *mut ApiError).cast());
        let mut error = empty_error();
        super::ex_docmd_retired::reovim_api_direct_remote_ui_disconnect(
            *slot::<u64>(channel, 0),
            &mut error,
            true,
        );
        if error.kind != -1 {
            super::ex_docmd_retired::reovim_ui_command_error(0, error.message);
            api_clear_error((&mut error as *mut ApiError).cast());
            return;
        }
        let mut message = ptr::null();
        let closed = super::ex_docmd_retired::reovim_channel_close_native(
            *slot::<u64>(channel, 0),
            id(0),
            &mut message,
        );
        if !closed && !message.is_null() {
            super::ex_docmd_retired::reovim_ui_command_error(0, message);
            return;
        }
        if cfg!(windows) {
            super::ex_docmd_retired::reovim_ui_command_console();
        }
        super::ex_docmd_retired::reovim_ui_command_log(*slot::<u64>(channel, 0));
    }
}
/// # Safety
/// Connect borrows the command address; error cleanup and optional process exit follow Native UI count semantics.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_connect(e: *mut Exarg) {
    unsafe {
        let stop = (*e).forceit != 0 && super::ex_docmd_retired::ui_active() == 1;
        let mut error = empty_error();
        super::ex_docmd_retired::reovim_api_direct_remote_ui_connect(
            *native::current_ui(),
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
            *native::exiting() = true;
            getout(0);
        }
    }
}
/// # Safety
/// Command argument and temporary modifier buffer are borrowed only during synchronous Lua execution.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_checkhealth(e: *mut Exarg) {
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
            use crate::ffi::libc_ext::strstr;
            super::ex_docmd_retired::reovim_ui_command_error(
                if !strstr(*native::runtimepath(), runtime).is_null() {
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
/// # Safety
/// Lua error objects remain owned until message emission and exactly one clear.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_lsp(e: *mut Exarg) {
    unsafe {
        let mut error = empty_error();
        super::ex_docmd_retired::reovim_ui_command_lua(1, ptr::null(), 0, (*e).arg, &mut error);
        if error.kind != -1 {
            super::ex_docmd_retired::reovim_ui_command_error(6, error.message);
        }
        api_clear_error((&mut error as *mut ApiError).cast());
    }
}
/// # Safety
/// Native error text is static; Exarg retains its borrowed pointer until command error processing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_nogui(e: *mut Exarg) {
    unsafe {
        (*e).errmsg = super::filename::filename_error_text(16).cast_mut();
    }
}
/// # Safety
/// Host exit callback is the nonreturning Native getout service.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_cquit(e: *mut Exarg) -> ! {
    unsafe {
        let status = if (*e).addr_count > 0 {
            (*e).line2
        } else {
            id(1)
        };
        super::ex_docmd_retired::ui_call_error_exit(i64::from(status));
        getout(status)
    }
}
/// # Safety
/// Tab/window traversal re-reads live Native next pointers and message globals across callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_tabs() {
    unsafe {
        let mut count = 1;
        native::kind(c"list_cmd".as_ptr().cast());
        super::ex_docmd_retired::msg_start();
        *native::scroll() = 1;
        let last = if crate::command::ex_docmd_retired::valid_tabpage(*native::last_tab()) {
            *slot::<*mut c_void>(*native::last_tab(), 1)
        } else {
            ptr::null_mut()
        };
        let mut tab = *(*native::range()).first_tab();
        while !tab.is_null() {
            if *native::interrupted() {
                break;
            }
            if *native::message_col() > 0 {
                msg_putchar(10);
            }
            write_tab_title(
                crate::command::ex_docmd_retired::filename_native::io(),
                crate::command::ex_docmd_retired::filename_native::IO_SIZE,
                count,
            );
            count += 1;
            super::ex_docmd_retired::msg_outtrans(
                crate::command::ex_docmd_retired::filename_native::io(),
                id(2),
                false,
            );
            os_breakcheck();
            let mut w = if tab == *(*native::range()).tab() {
                *(*native::range()).first_window()
            } else {
                *slot::<*mut c_void>(tab, 2)
            };
            while !w.is_null() {
                if *native::interrupted() {
                    break;
                }
                if !*slot::<bool>(w, 3) || *slot::<bool>(w, 4) {
                    w = read(w, 5, &*native::range());
                    continue;
                }
                msg_putchar(10);
                msg_putchar(i32::from(if w == *(*native::range()).window() {
                    b'>'
                } else if w == last {
                    b'#'
                } else {
                    b' '
                }));
                msg_putchar(32);
                let b = *slot::<*mut c_void>(w, 5);
                msg_putchar(i32::from(if super::ex_cmds_retired::bufIsChanged(b) {
                    b'+'
                } else {
                    b' '
                }));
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
                        *slot::<*mut u8>(b, 6),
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
                w = read(w, 5, &*native::range());
            }
            tab = read(tab, 10, &*native::range());
        }
    }
}
