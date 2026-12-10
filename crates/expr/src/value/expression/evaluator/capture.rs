//! Execute output capture saves and restores state across nested commands.
#[allow(unused_imports)]
use self::capture_funcs_retired::*;
use super::*;
const CAPTURE: *mut *mut GArray = capture_ga.get().cast();
/// # Safety
/// Capture state and values are native main-thread state; recursive commands preserve stack storage.
pub unsafe extern "C-unwind" fn reovim_execute_common(
    args: *mut Value,
    ret: *mut Value,
    offset: i32,
) {
    if safe_tv::is_secure() {
        return;
    }
    let saved_message = reovim_base::editor_globals::msg_silent();
    let saved_no_redirect = reovim_base::editor_globals::emsg_noredir();
    let saved_column = reovim_base::editor_globals::msg_col();
    // SAFETY: `args` has `offset + 2` valid slots, `ret` is writable, and capture globals live on the main thread.
    unsafe {
        let saved_error = reovim_base::editor_globals::emsg_silent();
        let saved_redirect = reovim_base::editor_globals::redir_off();
        let saved_capture = *CAPTURE;
        let mut echo = false;
        let optional = &*args.offset(offset as isize + 1);
        if optional.kind != UNKNOWN {
            let mut buf = [0u8; 65];
            let Some(mode) = safe_tv::get_string_buf(optional, &mut buf) else {
                return;
            };
            let bytes = mode.to_bytes();
            echo = bytes.is_empty();
            if bytes.starts_with(b"silent") {
                reovim_base::editor_globals::add_msg_silent(1);
            }
            if bytes == b"silent!" {
                reovim_base::editor_globals::set_emsg_silent(1);
                reovim_base::editor_globals::set_emsg_noredir(true);
            }
        } else {
            reovim_base::editor_globals::add_msg_silent(1);
        }
        let mut local = crate::value::expression::empty_byte_garray(80);
        *CAPTURE = &mut local;
        reovim_base::editor_globals::set_redir_off(false);
        if !echo {
            reovim_base::editor_globals::set_msg_col(0);
        }
        let input = &*args.offset(offset as isize);
        if input.kind != LIST {
            let mut buf = [0u8; 65];
            let cmd = safe_tv::get_string_buf(input, &mut buf).unwrap_or(c"");
            capture_funcs_retired::reovim_capture_command(cmd);
        } else if let Some(list) = TypvalRef::from_ref(input).as_list_ptr() {
            (*list).refs += 1;
            let mut cookie = ListLineCookie {
                list,
                item: (*list).first,
            };
            capture_funcs_retired::reovim_capture_lines(&mut cookie);
            crate::value::reovim_tv_list_unref(list);
        }
        reovim_base::editor_globals::set_msg_silent(saved_message);
        reovim_base::editor_globals::set_emsg_silent(saved_error);
        reovim_base::editor_globals::set_emsg_noredir(saved_no_redirect);
        reovim_base::editor_globals::set_redir_off(saved_redirect);
        reovim_base::editor_globals::set_msg_col(if echo { 0 } else { saved_column });
        garray::reovim_ga_append(*CAPTURE, 0);
        ValueMut::from_value(&mut *ret).set_owned_string((**CAPTURE).data);
        *CAPTURE = saved_capture;
    }
}
/// # Safety
/// Native builtin arguments follow execute_common contracts.
pub unsafe extern "C-unwind" fn reovim_f_execute(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller guarantees `args` and `ret` satisfy `reovim_execute_common` contracts.
    unsafe { reovim_execute_common(args, ret, 0) }
}

#[path = "capture_funcs_retired.rs"]
pub mod capture_funcs_retired;
