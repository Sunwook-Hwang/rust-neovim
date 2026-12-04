//! Execute output capture saves and restores state across nested commands.
#[allow(unused_imports)]
use self::capture_funcs_retired::*;
use super::*;
const MESSAGE_SILENT: *mut i32 = (&raw mut msg_silent).cast();
const ERROR_SILENT: *mut i32 = (&raw mut emsg_silent).cast();
const ERROR_NO_REDIRECT: *mut bool = (&raw mut emsg_noredir).cast();
const REDIRECT_OFF: *mut bool = (&raw mut redir_off).cast();
const CAPTURE: *mut *mut GArray = (&raw mut capture_ga).cast();
const COLUMN: *mut i32 = (&raw mut msg_col).cast();
/// # Safety
/// Capture state and values are native main-thread state; recursive commands preserve stack storage.
pub unsafe extern "C-unwind" fn reovim_execute_common(
    args: *mut Value,
    ret: *mut Value,
    offset: i32,
) {
    unsafe {
        let e = &vars::retired::reovim_evaluator_host;
        let v = &crate::value::typval_retired::reovim_value_host;
        let saved_message = *MESSAGE_SILENT;
        let saved_error = *ERROR_SILENT;
        let saved_no_redirect = *ERROR_NO_REDIRECT;
        let saved_redirect = *REDIRECT_OFF;
        let saved_capture = *CAPTURE;
        let saved_column = *COLUMN;
        let mut echo = false;
        if e.secure() {
            return;
        }
        let optional = args.offset(offset as isize + 1);
        if (*optional).kind != UNKNOWN {
            let mut buf = [0u8; 65];
            let mode = crate::value::reovim_tv_get_string_buf_chk(v, optional, buf.as_mut_ptr());
            if mode.is_null() {
                return;
            }
            let bytes = std::ffi::CStr::from_ptr(mode.cast()).to_bytes();
            echo = bytes.is_empty();
            if bytes.starts_with(b"silent") {
                *MESSAGE_SILENT += 1;
            }
            if bytes == b"silent!" {
                *ERROR_SILENT = 1;
                *ERROR_NO_REDIRECT = true;
            }
        } else {
            *MESSAGE_SILENT += 1;
        }
        let mut local = core::mem::MaybeUninit::<GArray>::uninit();
        garray::reovim_ga_init(v.array(), local.as_mut_ptr(), 1, 80);
        *CAPTURE = local.as_mut_ptr();
        *REDIRECT_OFF = false;
        if !echo {
            *COLUMN = 0;
        }
        let input = args.offset(offset as isize);
        if (*input).kind != LIST {
            let mut buf = [0u8; 65];
            let command = crate::value::reovim_tv_get_string_buf_chk(v, input, buf.as_mut_ptr());
            capture_funcs_retired::reovim_capture_command(if command.is_null() {
                v.empty()
            } else {
                command
            });
        } else {
            let list = (*input).data.list;
            if !list.is_null() {
                (*list).refs += 1;
                let mut cookie = ListLineCookie {
                    list,
                    item: (*list).first,
                };
                capture_funcs_retired::reovim_capture_lines(ptr::addr_of_mut!(cookie).cast());
                crate::value::reovim_tv_list_unref(v, list);
            }
        }
        *MESSAGE_SILENT = saved_message;
        *ERROR_SILENT = saved_error;
        *ERROR_NO_REDIRECT = saved_no_redirect;
        *REDIRECT_OFF = saved_redirect;
        *COLUMN = if echo { 0 } else { saved_column };
        garray::reovim_ga_append(v.array(), *CAPTURE, 0);
        (*ret).kind = STRING;
        (*ret).data.string = (**CAPTURE).data;
        *CAPTURE = saved_capture;
    }
}
/// # Safety
/// Native builtin arguments follow execute_common contracts.
pub unsafe extern "C-unwind" fn reovim_f_execute(args: *mut Value, ret: *mut Value) {
    unsafe { reovim_execute_common(args, ret, 0) }
}

#[path = "capture_funcs_retired.rs"]
pub mod capture_funcs_retired;
