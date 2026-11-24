//! Ex output redirection and file creation preserve Native resource ownership.
use super::{
    ranges::{Exarg, RangeHost},
    services::format_single_string,
};
use crate::{
    environment::expand::expand_env_save,
    filesystem::{descriptors::reovim_os_fopen, os_isdir, os_path_exists},
    message::{FormatArg, semsg_fmt},
    text::case_compare::strcasecmp,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct RedirectionHost {
    pub range: *const RangeHost,
    pub file: *mut *mut c_void,
    pub register: *mut i32,
    pub variable: *mut bool,
    pub off: *mut bool,
    pub unix: bool,
    pub close: unsafe extern "C" fn(*mut c_void) -> i32,
    pub variable_start: unsafe extern "C-unwind" fn(*mut u8, bool) -> i32,
    pub variable_stop: unsafe extern "C-unwind" fn(),
    pub write_register: unsafe extern "C-unwind" fn(i32, *const u8, isize, i32),
    pub mkdir: unsafe extern "C" fn(*const u8, i32) -> i32,
    pub strerror: unsafe extern "C" fn(i32) -> *const u8,
}
/// # Safety
/// Terminated file/mode strings are borrowed; returned stream is owned by the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_open_output(
    name: *mut u8,
    force: i32,
    mode: *mut u8,
    host: *const RedirectionHost,
) -> *mut c_void {
    unsafe {
        let h = &*host;
        if h.unix && os_isdir(name) {
            semsg_fmt(
                c"E17: \"%s\" is a directory".as_ptr().cast(),
                &[FormatArg::Str(name)],
            );
            return ptr::null_mut();
        }
        if force == 0 && *mode != b'a' && os_path_exists(name) {
            semsg_fmt(
                c"E189: \"%s\" exists (add ! to override)".as_ptr().cast(),
                &[FormatArg::Str(name)],
            );
            return ptr::null_mut();
        }
        let stream = reovim_os_fopen(name, mode);
        if stream.is_null() {
            semsg_fmt(
                c"E190: Cannot open \"%s\" for writing".as_ptr().cast(),
                &[FormatArg::Str(name)],
            );
        }
        stream
    }
}
/// # Safety
/// Redirection stream/variable services retain Native close and callback ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_close_redirection(host: *const RedirectionHost) {
    unsafe {
        let h = &*host;
        if !(*h.file).is_null() {
            (h.close)(*h.file);
            *h.file = ptr::null_mut();
        }
        *h.register = 0;
        if *h.variable {
            (h.variable_stop)();
            *h.variable = false;
        }
    }
}
/// # Safety
/// Ex argument remains borrowed; globals are reread after resource and variable callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_redir(e: *mut Exarg, host: *const RedirectionHost) {
    unsafe {
        let h = &*host;
        let args = &*(*(*h.range).lookup).arguments;
        let mut arg = (*e).arg;
        if strcasecmp(arg, c"END".as_ptr().cast()) == 0 {
            reovim_cmd_close_redirection(host);
        } else {
            if *arg == b'>' {
                arg = arg.add(1);
                let mode = if *arg == b'>' {
                    arg = arg.add(1);
                    c"a".as_ptr().cast_mut().cast()
                } else {
                    c"w".as_ptr().cast_mut().cast()
                };
                arg = crate::text::reovim_text_skipwhite(arg);
                reovim_cmd_close_redirection(host);
                let name = expand_env_save(arg);
                if name.is_null() {
                    return;
                }
                *h.file = reovim_cmd_open_output(name, (*e).forceit, mode, host);
                crate::allocation::reovim_xfree(name.cast(), args.allocation);
            } else if *arg == b'@' {
                reovim_cmd_close_redirection(host);
                arg = arg.add(1);
                if (args.valid_register)(i32::from(*arg as i8), true) && *arg != b'_' {
                    *h.register = i32::from(*arg);
                    arg = arg.add(1);
                    if *arg == b'>' && *arg.add(1) == b'>' {
                        arg = arg.add(2);
                    } else {
                        if *arg == b'>' {
                            arg = arg.add(1);
                        }
                        unsafe extern "C" {
                            fn isupper(c: i32) -> i32;
                        }
                        if *arg == 0 && isupper(*h.register) == 0 {
                            (h.write_register)(*h.register, c"".as_ptr().cast(), 0, 0);
                        }
                    }
                }
                if *arg != 0 {
                    *h.register = 0;
                    semsg_fmt(
                        c"E475: Invalid argument: %s".as_ptr().cast(),
                        &[FormatArg::Str((*e).arg)],
                    );
                }
            } else if *arg == b'=' && *arg.add(1) == b'>' {
                reovim_cmd_close_redirection(host);
                arg = arg.add(2);
                let append = *arg == b'>';
                if append {
                    arg = arg.add(1);
                }
                if (h.variable_start)(crate::text::reovim_text_skipwhite(arg), append) == 1 {
                    *h.variable = true;
                }
            } else {
                semsg_fmt(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    &[FormatArg::Str((*e).arg)],
                );
            }
        }
        if !(*h.file).is_null() || *h.register != 0 || *h.variable {
            *h.off = false;
        }
    }
}
/// # Safety
/// Name is terminated; Native mkdir status and strerror are preserved verbatim.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_mkdir(
    name: *const u8,
    mode: i32,
    host: *const RedirectionHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let result = (h.mkdir)(name, mode);
        if result != 0 {
            semsg_fmt(
                c"E739: Cannot create directory %s: %s".as_ptr().cast(),
                &[FormatArg::Str(name), FormatArg::Str((h.strerror)(result))],
            );
            0
        } else {
            1
        }
    }
}
/// # Safety
/// Output has DIALOG_MSG_SIZE bytes; format/name are Native terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_dialog_message(
    output: *mut u8,
    format: *const u8,
    name: *const u8,
    _host: *const RedirectionHost,
) {
    unsafe {
        format_single_string(
            output,
            1000,
            format,
            if name.is_null() {
                c"Untitled".as_ptr().cast()
            } else {
                name
            },
        );
    }
}

crate::foundations::layout!(
    reovim_ex_redirection_host_layout,
    RedirectionHost {
        range,
        file,
        register,
        variable,
        off,
        unix,
        close,
        variable_start,
        variable_stop,
        write_register,
        mkdir,
        strerror
    }
);
