//! Input builtins use the existing Rust prompt and typeahead implementations directly.
use self::input_builtins_funcs_retired::{
    Rows, cmdline_row, ga_userinput_ptr, inputsecret_get, inputsecret_set, msg_row, p_verbose,
};
use super::*;
use crate::value::abi_types::SavedTypeahead;
use reovim_features::safe_facade::tv_string_or_empty as string;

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
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe {
        reovim_base::editor_globals::set_cmdline_star(
            reovim_base::editor_globals::cmdline_star() + 1,
        );
        inputsecret_set(true);
        reovim_f_input(args, ret);
        reovim_base::editor_globals::set_cmdline_star(
            reovim_base::editor_globals::cmdline_star() - 1,
        );
        inputsecret_set(false);
    }
}

pub(crate) unsafe fn reovim_f_inputlist(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value on the main thread.
    unsafe {
        if (*args).kind != LIST {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E686: Argument of %s must be a List".as_ptr().cast(),
                c"inputlist()".as_ptr().cast(),
            );
            return;
        }
        funcs_retired::native::msg_ext_set_kind(c"confirm".as_ptr().cast());
        funcs_retired::native::msg_start();
        *ROW = *ROWS - 1;
        reovim_base::editor_globals::set_lines_left(*ROWS);
        reovim_base::editor_globals::set_msg_scroll(1);
        funcs_retired::native::msg_clr_eos();
        let list = (*args).data.list;
        let mut item = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !item.is_null() {
            let mut buf = [0u8; 65];
            funcs_retired::native::msg_puts(string(ptr::addr_of!((*item).value), buf.as_mut_ptr()));
            if !input_builtins_funcs_retired::reovim_evaluator_input_messages()
                || !(*item).next.is_null()
            {
                funcs_retired::native::msg_putchar(10);
            }
            item = (*item).next;
        }
        let mut mouse = false;
        let mut selected =
            funcs_retired::native::prompt_for_input(ptr::null_mut(), 0, false, &mut mouse);
        if mouse {
            selected = if list.is_null() { 0 } else { (*list).len }
                - (*COMMAND_ROW - reovim_base::editor_globals::mouse_row());
        }
        (*ret).data.number = i64::from(selected);
    }
}

pub(crate) unsafe fn reovim_f_inputsave(_args: *mut Value, _ret: *mut Value) {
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

pub(crate) unsafe fn reovim_f_inputrestore(_args: *mut Value, ret: *mut Value) {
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
            (*ret).data.number = 1;
        }
    }
}

pub(crate) unsafe fn reovim_f_feedkeys(args: *mut Value, _ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array on the main thread.
    unsafe {
        if crate::value::expression::evaluator::eval_host::secure() {
            return;
        }
        let mut keybuf = [0u8; 65];
        let mut flagbuf = [0u8; 65];
        let keys = string(args, keybuf.as_mut_ptr());
        let flags = if (*args.add(1)).kind != UNKNOWN {
            string(args.add(1), flagbuf.as_mut_ptr())
        } else {
            ptr::null()
        };
        funcs_retired::native::reovim_api_indirect_reovim_evaluator_input_feed(keys, flags);
    }
}

pub(crate) unsafe fn reovim_f_fnameescape(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let mut buf = [0u8; 65];
        (*ret).data.string =
            crate::completion::reovim_vim_strsave_fnameescape(string(args, buf.as_mut_ptr()), 0);
        (*ret).kind = STRING;
    }
}

#[path = "input_builtins_funcs_retired.rs"]
pub(crate) mod input_builtins_funcs_retired;
