//! Ex UI connection, Lua command dispatch and tab-list controllers.
use super::{
    buffer_commands::BufferCommandHost,
    navigation::NavigationHost,
    ranges::{Exarg, RangeHost, read},
};
use crate::{
    api::helpers::api_clear_error, decoration::ApiError, environment::access::os_getenv_noalloc,
    event::lifecycle::leave::getout, input::os::os_breakcheck, message::msg_putchar,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct UiCommandHost {
    pub range: *const RangeHost,
    pub navigation: *const NavigationHost,
    pub buffers: *const BufferCommandHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub current_ui: *const u64,
    pub exiting: *mut bool,
    pub modifiers: *mut c_void,
    pub modifier_tab: *const i32,
    pub modifier_split: *const i32,
    pub runtimepath: *const *mut u8,
    pub last_tab: *const *mut c_void,
    pub interrupted: *const bool,
    pub scroll: *mut i32,
    pub message_col: *const i32,
    pub windows: bool,
    pub detach: unsafe extern "C" fn(u64, bool, *mut ApiError),
    pub kind: unsafe extern "C" fn(*const u8),
    pub home_replace: unsafe extern "C" fn(*const c_void, *const u8, *mut u8, usize, bool) -> usize,
}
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
unsafe fn id(h: &UiCommandHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn slot<T>(p: *mut c_void, i: usize, h: &UiCommandHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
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
pub unsafe extern "C-unwind" fn reovim_ex_detach(e: *mut Exarg, host: *const UiCommandHost) {
    unsafe {
        let h = &*host;
        if !e.is_null() && (*e).forceit != 0 {
            super::ex_docmd_retired::reovim_ui_command_error(
                0,
                c"bang (!) not supported yet".as_ptr().cast(),
            );
            return;
        }
        if *h.current_ui == 0 {
            super::ex_docmd_retired::reovim_ui_command_error(0, c"UI not attached".as_ptr().cast());
            return;
        }
        let channel = super::ex_docmd_retired::reovim_channel_find_native(*h.current_ui);
        if channel.is_null() {
            super::ex_docmd_retired::reovim_ui_command_error(1, ptr::null());
            return;
        }
        let mut error = empty_error();
        (h.detach)(*slot::<u64>(channel, 0, h), true, &mut error);
        api_clear_error((&mut error as *mut ApiError).cast());
        let mut error = empty_error();
        super::ex_docmd_retired::reovim_api_direct_remote_ui_disconnect(
            *slot::<u64>(channel, 0, h),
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
            *slot::<u64>(channel, 0, h),
            id(h, 0),
            &mut message,
        );
        if !closed && !message.is_null() {
            super::ex_docmd_retired::reovim_ui_command_error(0, message);
            return;
        }
        if h.windows {
            super::ex_docmd_retired::reovim_ui_command_console();
        }
        super::ex_docmd_retired::reovim_ui_command_log(*slot::<u64>(channel, 0, h));
    }
}
/// # Safety
/// Connect borrows the command address; error cleanup and optional process exit follow Native UI count semantics.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_connect(e: *mut Exarg, host: *const UiCommandHost) {
    unsafe {
        let h = &*host;
        let stop = (*e).forceit != 0 && super::ex_docmd_retired::ui_active() == 1;
        let mut error = empty_error();
        super::ex_docmd_retired::reovim_api_direct_remote_ui_connect(
            *h.current_ui,
            (*e).arg,
            &mut error,
        );
        if error.kind != -1 {
            super::ex_docmd_retired::reovim_ui_command_error(0, error.message);
            api_clear_error((&mut error as *mut ApiError).cast());
            return;
        }
        reovim_ex_detach(ptr::null_mut(), host);
        if stop {
            *h.exiting = true;
            getout(0);
        }
    }
}
/// # Safety
/// Command argument and temporary modifier buffer are borrowed only during synchronous Lua execution.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_checkhealth(e: *mut Exarg, host: *const UiCommandHost) {
    unsafe {
        let h = &*host;
        let mut error = empty_error();
        let mut mods = [0u8; 1024];
        let mut len = 0;
        if *h.modifier_tab > 0 || *h.modifier_split != 0 {
            let mut multi = false;
            len = super::ex_docmd_retired::add_win_cmd_modifiers(
                mods.as_mut_ptr(),
                h.modifiers,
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
                if !strstr(*h.runtimepath, runtime).is_null() {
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
pub unsafe extern "C-unwind" fn reovim_ex_lsp(e: *mut Exarg, host: *const UiCommandHost) {
    unsafe {
        let _h = &*host;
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
pub unsafe extern "C" fn reovim_ex_nogui(e: *mut Exarg, _host: *const UiCommandHost) {
    unsafe {
        (*e).errmsg = super::filename::filename_error_text(16).cast_mut();
    }
}
/// # Safety
/// Host exit callback is the nonreturning Native getout service.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_cquit(e: *mut Exarg, host: *const UiCommandHost) -> ! {
    unsafe {
        let h = &*host;
        let status = if (*e).addr_count > 0 {
            (*e).line2
        } else {
            id(h, 1)
        };
        super::ex_docmd_retired::ui_call_error_exit(i64::from(status));
        getout(status)
    }
}
/// # Safety
/// Tab/window traversal re-reads live Native next pointers and message globals across callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_tabs(host: *const UiCommandHost) {
    unsafe {
        let h = &*host;
        let mut count = 1;
        (h.kind)(c"list_cmd".as_ptr().cast());
        super::ex_docmd_retired::msg_start();
        *h.scroll = 1;
        let last = if crate::command::ex_docmd_retired::valid_tabpage(*h.last_tab) {
            *slot::<*mut c_void>(*h.last_tab, 1, h)
        } else {
            ptr::null_mut()
        };
        let mut tab = *(*h.range).first_tab();
        while !tab.is_null() {
            if *h.interrupted {
                break;
            }
            if *h.message_col > 0 {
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
                id(h, 2),
                false,
            );
            os_breakcheck();
            let mut w = if tab == *(*h.range).tab() {
                *(*h.range).first_window()
            } else {
                *slot::<*mut c_void>(tab, 2, h)
            };
            while !w.is_null() {
                if *h.interrupted {
                    break;
                }
                if !*slot::<bool>(w, 3, h) || *slot::<bool>(w, 4, h) {
                    w = read(w, 5, &*h.range);
                    continue;
                }
                msg_putchar(10);
                msg_putchar(i32::from(if w == *(*h.range).window() {
                    b'>'
                } else if w == last {
                    b'#'
                } else {
                    b' '
                }));
                msg_putchar(32);
                let b = *slot::<*mut c_void>(w, 5, h);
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
                    (h.home_replace)(
                        b,
                        *slot::<*mut u8>(b, 6, h),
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
                w = read(w, 5, &*h.range);
            }
            tab = read(tab, 10, &*h.range);
        }
    }
}
