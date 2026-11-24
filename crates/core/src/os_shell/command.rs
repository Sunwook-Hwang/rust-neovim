//! Shell command orchestration, v:shell_error and redirected output.
use super::{
    argv::reovim_shell_build_argv,
    io::{reovim_read_input, reovim_write_output},
    process::reovim_do_os_system,
};
use crate::{
    allocation::{xfree, xmalloc},
    command::{substitution::reovim_filter_command, write_commands::reovim_write_secure},
    decoration::NativeVec,
    fileio::temp_host,
    filesystem::{operations::reovim_os_remove, reovim_os_fopen},
    message::{self, Host},
    os_signal::{reovim_signal_accept_deadly, reovim_signal_reject_deadly},
    profile::{ProfileHost, reovim_profile_child_enter, reovim_profile_child_exit},
    quickfix::dummy::substitution_host,
    ui,
    value::expression::evaluator::vars::reovim_vars_set_number,
};
use core::{
    ffi::{CStr, c_long, c_void},
    mem, ptr, slice,
};

pub(super) const SHELL_OPT_EXPAND: i32 = 2;
const SHELL_OPT_DO_OUT: i32 = 4;
pub(super) const SHELL_OPT_SILENT: i32 = 8;
const SHELL_OPT_READ: i32 = 16;
const SHELL_OPT_WRITE: i32 = 32;
pub(super) const SHELL_OPT_HIDE_MESS: i32 = 64;
const MODE_EXTERNCMD: i32 = 0x5000;
const PROF_YES: i32 = 1;
const VV_SHELL_ERROR: i32 = 6;
const UI_MESSAGES: i32 = 4;
pub(super) const SEEK_SET: i32 = 0;
pub(super) const SEEK_END: i32 = 2;
pub(super) const MAXPATHL: usize = 4096;
pub(super) const READBIN: &CStr = c"rb";

pub(super) use crate::ffi::libc_ext::fclose;

pub(crate) unsafe fn reovim_text_gettext(message: *const u8) -> *const u8 {
    unsafe { crate::text::strings_retired::reovim_text_gettext(message).cast_const() }
}

unsafe extern "C" {
    pub(super) static reovim_message_core_host: Host;
    static reovim_profile_host: ProfileHost;
    pub(super) fn fseek(f: *mut c_void, offset: c_long, whence: i32) -> i32;
    pub(super) fn ftell(f: *mut c_void) -> c_long;
    pub(super) fn fread(out: *mut c_void, size: usize, num: usize, f: *mut c_void) -> usize;
}
pub(super) unsafe fn check_secure() -> bool {
    unsafe { reovim_write_secure(&raw const crate::command::ex_cmds_retired::reovim_write_host) }
}
pub(super) unsafe fn vim_tempname() -> *mut u8 {
    unsafe { (*temp_host()).tempname() }
}
pub(super) unsafe fn free(p: *mut u8) {
    unsafe {
        xfree(p.cast());
    }
}
unsafe extern "C" fn reovim_os_call_shell(cmd: *mut u8, flags: i32, extra: *mut u8) -> i32 {
    unsafe {
        let msg = &reovim_message_core_host;
        let previous = *(&raw const crate::startup::globals_retired::State).cast::<i32>();
        let mut input: NativeVec<u8> = mem::zeroed();
        let mut output = ptr::null_mut();
        let mut dest = ptr::null_mut();
        let mut forward = flags & (SHELL_OPT_HIDE_MESS | SHELL_OPT_EXPAND) == 0;
        reovim_signal_reject_deadly();
        if forward {
            *(&raw mut crate::startup::globals_retired::State).cast::<i32>() = MODE_EXTERNCMD;
            if flags & SHELL_OPT_WRITE != 0 {
                reovim_read_input(&mut input);
            }
            if flags & SHELL_OPT_READ != 0 {
                dest = &mut output;
                forward = false;
            } else if flags & SHELL_OPT_DO_OUT != 0 {
                forward = false;
            }
        }
        let mut nread = 0;
        let emsg_silent = *(&raw const crate::startup::globals_retired::emsg_silent).cast::<i32>();
        let code = reovim_do_os_system(
            reovim_shell_build_argv(cmd, extra),
            input.items,
            input.size,
            dest,
            &mut nread,
            emsg_silent != 0,
            forward,
        );
        free(input.items);
        if !output.is_null() {
            reovim_write_output(output, nread, true);
            free(output);
        }
        if *(&raw const crate::startup::globals_retired::emsg_silent).cast::<i32>() == 0
            && code != 0
            && flags & SHELL_OPT_SILENT == 0
        {
            message::reovim_msg_ext_set_kind(c"shell_ret".as_ptr().cast(), msg);
            if !ui::reovim_ui_has(UI_MESSAGES, msg.ui) {
                message::reovim_msg_putchar(10, msg);
            }
            message::reovim_msg_puts(reovim_text_gettext(c"shell returned ".as_ptr().cast()), msg);
            message::reovim_msg_outnum(code, msg);
        }
        *(&raw mut crate::startup::globals_retired::State).cast::<i32>() = previous;
        reovim_signal_accept_deadly();
        code
    }
}
pub(crate) unsafe fn message_host() -> *const Host {
    &raw const reovim_message_core_host
}

pub(crate) unsafe extern "C" fn reovim_call_shell(cmd: *mut u8, flags: i32, extra: *mut u8) -> i32 {
    unsafe {
        let msg = &reovim_message_core_host;
        let p_sh = *(&raw const crate::startup::globals_retired::p_sh).cast::<*mut u8>();
        if *(&raw const crate::startup::globals_retired::p_verbose).cast::<i64>() > 3 {
            message::reovim_verbose_enter(msg);
            message::smsg_fmt(
                0,
                reovim_text_gettext(c"Executing command: \"%s\"".as_ptr().cast()),
                &[message::FormatArg::Str(if cmd.is_null() {
                    p_sh
                } else {
                    cmd
                })],
            );
            message::reovim_msg_putchar(10, msg);
            message::reovim_verbose_leave(msg);
        }
        let mut time = 0;
        if *(&raw const crate::startup::globals_retired::do_profiling).cast::<i32>() == PROF_YES {
            reovim_profile_child_enter(&mut time, &raw const reovim_profile_host);
        }
        let code = if *p_sh == 0 {
            message::emsg(reovim_text_gettext(
                (&raw const crate::startup::globals_retired::e_shellempty).cast(),
            ));
            -1
        } else {
            crate::tag::retired::tag_freematch();
            reovim_os_call_shell(cmd, flags, extra)
        };
        reovim_vars_set_number(VV_SHELL_ERROR, i64::from(code), msg.vars);
        if *(&raw const crate::startup::globals_retired::do_profiling).cast::<i32>() == PROF_YES {
            reovim_profile_child_exit(&mut time, &raw const reovim_profile_host);
        }
        code
    }
}
unsafe fn read_temp(path: *mut u8, ret_len: *mut usize) -> *mut u8 {
    unsafe {
        let f = reovim_os_fopen(path, READBIN.as_ptr().cast());
        let len = if f.is_null() || fseek(f, 0, SEEK_END) == -1 {
            -1
        } else {
            ftell(f)
        };
        if len == -1 || fseek(f, 0, SEEK_SET) == -1 {
            message::semsg_fmt(
                reovim_text_gettext(
                    (&raw const crate::startup::globals_retired::e_cannot_read_from_str_2).cast(),
                ),
                &[message::FormatArg::Str(path)],
            );
            if !f.is_null() {
                fclose(f);
            }
            return ptr::null_mut();
        }
        let len = len as usize;
        let out = xmalloc(len + 1).cast::<u8>();
        let n = fread(out.cast(), 1, len, f);
        fclose(f);
        reovim_os_remove(path);
        if n != len {
            message::semsg_fmt(
                reovim_text_gettext(
                    (&raw const crate::startup::globals_retired::e_cant_read_file_str).cast(),
                ),
                &[message::FormatArg::Str(path)],
            );
            free(out);
            return ptr::null_mut();
        }
        if ret_len.is_null() {
            for b in slice::from_raw_parts_mut(out, len) {
                if *b == 0 {
                    *b = 1;
                }
            }
            *out.add(len) = 0;
        } else {
            *ret_len = len;
        }
        out
    }
}
pub(crate) unsafe extern "C" fn reovim_get_cmd_output(
    cmd: *mut u8,
    input: *mut u8,
    flags: i32,
    ret_len: *mut usize,
) -> *mut u8 {
    unsafe {
        if check_secure() {
            return ptr::null_mut();
        }
        let temp = vim_tempname();
        if temp.is_null() {
            message::emsg(reovim_text_gettext(
                (&raw const crate::startup::globals_retired::e_notmp).cast(),
            ));
            return ptr::null_mut();
        }
        let command = reovim_filter_command(cmd, input, temp, false, substitution_host());
        *(&raw mut crate::startup::globals_retired::no_check_timestamps).cast::<i32>() += 1;
        reovim_call_shell(
            command,
            SHELL_OPT_DO_OUT | SHELL_OPT_EXPAND | flags,
            ptr::null_mut(),
        );
        *(&raw mut crate::startup::globals_retired::no_check_timestamps).cast::<i32>() -= 1;
        free(command);
        let output = read_temp(temp, ret_len);
        free(temp);
        output
    }
}

/// # Safety
/// Retains Neovim's `os_call_shell` C entry point contract.
#[unsafe(export_name = "os_call_shell")]
pub unsafe extern "C" fn entry_os_call_shell(cmd: *mut u8, opts: i32, extra_args: *mut u8) -> i32 {
    unsafe { reovim_os_call_shell(cmd, opts, extra_args) }
}

/// # Safety
/// Retains Neovim's `call_shell` C entry point contract.
#[unsafe(export_name = "call_shell")]
pub unsafe extern "C" fn entry_call_shell(
    cmd: *mut u8,
    opts: i32,
    extra_shell_arg: *mut u8,
) -> i32 {
    unsafe { reovim_call_shell(cmd, opts, extra_shell_arg) }
}

/// # Safety
/// Retains Neovim's `get_cmd_output` C entry point contract.
#[unsafe(export_name = "get_cmd_output")]
pub unsafe extern "C" fn entry_get_cmd_output(
    cmd: *mut u8,
    infile: *mut u8,
    flags: i32,
    ret_len: *mut usize,
) -> *mut u8 {
    unsafe { reovim_get_cmd_output(cmd, infile, flags, ret_len) }
}
