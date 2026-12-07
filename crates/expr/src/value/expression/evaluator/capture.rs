//! Execute output capture saves and restores state across nested commands.
#[allow(unused_imports)]
use self::capture_funcs_retired::*;
use super::*;
const ERROR_SILENT: *mut i32 = emsg_silent.get().cast();
const REDIRECT_OFF: *mut bool = redir_off.get().cast();
const CAPTURE: *mut *mut GArray = capture_ga.get().cast();
/// # Safety
/// Capture state and values are native main-thread state; recursive commands preserve stack storage.
pub unsafe extern "C-unwind" fn reovim_execute_common(
    args: *mut Value,
    ret: *mut Value,
    offset: i32,
) {
    unsafe {
        let saved_message = reovim_base::editor_globals::msg_silent();
        let saved_error = *ERROR_SILENT;
        let saved_no_redirect = reovim_base::editor_globals::emsg_noredir();
        let saved_redirect = *REDIRECT_OFF;
        let saved_capture = *CAPTURE;
        let saved_column = reovim_base::editor_globals::msg_col();
        let mut echo = false;
        if super::eval_host::secure() {
            return;
        }
        let optional = args.offset(offset as isize + 1);
        if (*optional).kind != UNKNOWN {
            let mut buf = [0u8; 65];
            let mode = crate::value::reovim_tv_get_string_buf_chk(optional, buf.as_mut_ptr());
            if mode.is_null() {
                return;
            }
            let bytes = std::ffi::CStr::from_ptr(mode.cast()).to_bytes();
            echo = bytes.is_empty();
            if bytes.starts_with(b"silent") {
                reovim_base::editor_globals::add_msg_silent(1);
            }
            if bytes == b"silent!" {
                *ERROR_SILENT = 1;
                reovim_base::editor_globals::set_emsg_noredir(true);
            }
        } else {
            reovim_base::editor_globals::add_msg_silent(1);
        }
        let mut local = core::mem::MaybeUninit::<GArray>::uninit();
        garray::reovim_ga_init(local.as_mut_ptr(), 1, 80);
        *CAPTURE = local.as_mut_ptr();
        *REDIRECT_OFF = false;
        if !echo {
            reovim_base::editor_globals::set_msg_col(0);
        }
        let input = args.offset(offset as isize);
        if (*input).kind != LIST {
            let mut buf = [0u8; 65];
            let command = crate::value::reovim_tv_get_string_buf_chk(input, buf.as_mut_ptr());
            capture_funcs_retired::reovim_capture_command(if command.is_null() {
                crate::value::host::empty()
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
                crate::value::reovim_tv_list_unref(list);
            }
        }
        reovim_base::editor_globals::set_msg_silent(saved_message);
        *ERROR_SILENT = saved_error;
        reovim_base::editor_globals::set_emsg_noredir(saved_no_redirect);
        *REDIRECT_OFF = saved_redirect;
        reovim_base::editor_globals::set_msg_col(if echo { 0 } else { saved_column });
        garray::reovim_ga_append(*CAPTURE, 0);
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
