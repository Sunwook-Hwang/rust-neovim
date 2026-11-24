//! Execute output capture saves and restores state across nested commands.
use super::*;
#[repr(C)]
pub struct CaptureHost {
    evaluator: *const EvaluatorHost,
    message_silent: *mut i32,
    error_silent: *mut i32,
    error_no_redirect: *mut bool,
    redirect_off: *mut bool,
    capture: *mut *mut GArray,
    column: *mut i32,
}
/// # Safety
/// Capture state and values are native main-thread state; recursive commands preserve stack storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_execute_common(
    host: *const CaptureHost,
    args: *mut Value,
    ret: *mut Value,
    offset: i32,
) {
    unsafe {
        let h = &*host;
        let e = &*h.evaluator;
        let v = &*(*e.expression).value;
        let saved_message = *h.message_silent;
        let saved_error = *h.error_silent;
        let saved_no_redirect = *h.error_no_redirect;
        let saved_redirect = *h.redirect_off;
        let saved_capture = *h.capture;
        let saved_column = *h.column;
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
                *h.message_silent += 1;
            }
            if bytes == b"silent!" {
                *h.error_silent = 1;
                *h.error_no_redirect = true;
            }
        } else {
            *h.message_silent += 1;
        }
        let mut local = core::mem::MaybeUninit::<GArray>::uninit();
        garray::reovim_ga_init(v.array, local.as_mut_ptr(), 1, 80);
        *h.capture = local.as_mut_ptr();
        *h.redirect_off = false;
        if !echo {
            *h.column = 0;
        }
        let input = args.offset(offset as isize);
        if (*input).kind != LIST {
            let mut buf = [0u8; 65];
            let command = crate::value::reovim_tv_get_string_buf_chk(v, input, buf.as_mut_ptr());
            capture_funcs_retired::reovim_capture_command(if command.is_null() {
                v.empty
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
        *h.message_silent = saved_message;
        *h.error_silent = saved_error;
        *h.error_no_redirect = saved_no_redirect;
        *h.redirect_off = saved_redirect;
        *h.column = if echo { 0 } else { saved_column };
        garray::reovim_ga_append(v.array, *h.capture, 0);
        (*ret).kind = STRING;
        (*ret).data.string = (**h.capture).data;
        *h.capture = saved_capture;
    }
}
/// # Safety
/// Native builtin arguments follow execute_common contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_f_execute(
    host: *const CaptureHost,
    args: *mut Value,
    ret: *mut Value,
) {
    unsafe { reovim_execute_common(host, args, ret, 0) }
}
crate::foundations::layout!(
    reovim_capture_layout,
    CaptureHost {
        evaluator,
        message_silent,
        error_silent,
        error_no_redirect,
        redirect_off,
        capture,
        column
    },
    ListLineCookie { list, item }
);

#[path = "capture_funcs_retired.rs"]
pub(crate) mod capture_funcs_retired;
