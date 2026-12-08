//! Input builtins use the existing Rust prompt and typeahead implementations directly.
use self::input_builtins_funcs_retired::{
    Rows, cmdline_row, ga_userinput_ptr, inputsecret_get, inputsecret_set, msg_row, p_verbose,
};
use super::*;
use crate::value::ValueMut;
use crate::value::abi_types::SavedTypeahead;
use crate::value::expression::safe_tv;

const VERBOSE: *const i64 = p_verbose.get().cast_const().cast();
const ROW: *mut i32 = msg_row.get().cast();
const ROWS: *const i32 = Rows.get().cast_const().cast();
const COMMAND_ROW: *const i32 = cmdline_row.get().cast_const().cast();

pub(crate) unsafe fn reovim_f_input(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe { crate::completion::reovim_get_user_input(args, ret, false, inputsecret_get()) }
}

pub(crate) unsafe fn reovim_f_inputdialog(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe { crate::completion::reovim_get_user_input(args, ret, true, inputsecret_get()) }
}

pub(crate) unsafe fn reovim_f_inputsecret(args: *mut Value, ret: *mut Value) {
    reovim_base::editor_globals::set_cmdline_star(reovim_base::editor_globals::cmdline_star() + 1);
    inputsecret_set(true);
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe { reovim_f_input(args, ret) };
    reovim_base::editor_globals::set_cmdline_star(reovim_base::editor_globals::cmdline_star() - 1);
    inputsecret_set(false);
}

pub(crate) fn reovim_f_inputlist(args: &mut [Value], ret: &mut Value) {
    if args[0].kind != LIST {
        safe_tv::emit_string_error(c"E686: Argument of %s must be a List", c"inputlist()");
        return;
    }
    let item_count = safe_tv::list_ref(&args[0]).map_or(0, |l| l.len);
    let mut mouse = false;
    // SAFETY: `args[0]` is a live `LIST` and message globals are valid on the editor main thread.
    let selected = unsafe {
        funcs_retired::native::msg_ext_set_kind(c"confirm".as_ptr().cast());
        funcs_retired::native::msg_start();
        *ROW = *ROWS - 1;
        reovim_base::editor_globals::set_lines_left(*ROWS);
        reovim_base::editor_globals::set_msg_scroll(1);
        funcs_retired::native::msg_clr_eos();
        let ui_messages = input_builtins_funcs_retired::reovim_evaluator_input_messages();
        for (idx, item) in safe_tv::ListIter::from_val(&args[0]).enumerate() {
            let mut buf = [0u8; 65];
            let text = safe_tv::get_string_buf(item, &mut buf).unwrap_or(c"");
            funcs_retired::native::msg_puts(text.as_ptr().cast());
            if !ui_messages || (idx + 1) < item_count as usize {
                funcs_retired::native::msg_putchar(10);
            }
        }
        let mut selected =
            funcs_retired::native::prompt_for_input(ptr::null_mut(), 0, false, &mut mouse);
        if mouse {
            selected = item_count - (*COMMAND_ROW - reovim_base::editor_globals::mouse_row());
        }
        selected
    };
    safe_tv::set_number(ret, i64::from(selected));
}

pub(crate) fn reovim_f_inputsave(_args: *mut Value, _ret: *mut Value) {
    // SAFETY: Saves typeahead buffer into ga_userinput_ptr() array via L5 input downcall.
    unsafe {
        let p = garray::reovim_ga_append_via_ptr(
            ga_userinput_ptr(),
            core::mem::size_of::<SavedTypeahead>(),
        )
        .cast::<SavedTypeahead>();
        crate::upcalls_l5_input::reovim_upcall_l5i_buf_save_typeahead(p.cast());
    }
}

pub(crate) fn reovim_f_inputrestore(ret: &mut Value) {
    // SAFETY: Restores typeahead buffer from ga_userinput_ptr() array via L5 input downcall.
    unsafe {
        if (*ga_userinput_ptr()).len != 0 {
            (*ga_userinput_ptr()).len -= 1;
            crate::upcalls_l5_input::reovim_upcall_l5i_buf_restore_typeahead(
                (*ga_userinput_ptr())
                    .data
                    .cast::<SavedTypeahead>()
                    .offset((*ga_userinput_ptr()).len as isize)
                    .cast(),
            );
        } else if *VERBOSE > 1 {
            funcs_retired::native::verb_msg(crate::value::typval_retired::reovim_value_translate(
                c"called inputrestore() more often than inputsave()"
                    .as_ptr()
                    .cast(),
            ));
            safe_tv::set_number(ret, 1);
        }
    }
}

pub(crate) fn reovim_f_feedkeys(args: &mut [Value], _ret: &mut Value) {
    if safe_tv::is_secure() {
        return;
    }
    let mut keybuf = [0u8; 65];
    let mut flagbuf = [0u8; 65];
    let keys = safe_tv::get_string_buf(&args[0], &mut keybuf).unwrap_or(c"");
    let flags = args
        .get(1)
        .map(|arg1| safe_tv::get_string_buf(arg1, &mut flagbuf).unwrap_or(c""));
    // SAFETY: `keys` and optional `flags` are valid NUL-terminated CStrs on the editor main thread.
    unsafe {
        funcs_retired::native::reovim_api_indirect_reovim_evaluator_input_feed(
            keys.as_ptr().cast(),
            flags.map_or(ptr::null(), |f| f.as_ptr().cast()),
        );
    }
}

pub(crate) fn reovim_f_fnameescape(args: &mut [Value], ret: &mut Value) {
    let mut buf = [0u8; 65];
    let path = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
    // SAFETY: `path` is a valid NUL-terminated CStr on the editor main thread.
    let escaped =
        unsafe { crate::completion::reovim_vim_strsave_fnameescape(path.as_ptr().cast(), 0) };
    ValueMut::from_value(ret).set_owned_string(escaped);
}

#[path = "input_builtins_funcs_retired.rs"]
pub(crate) mod input_builtins_funcs_retired;
