//! Input builtins use the existing Rust prompt and typeahead implementations directly.
use self::input_builtins_funcs_retired::{inputsecret_get, inputsecret_set};
use super::lvalue::OwnedValue;
use super::*;
use crate::value::expression::safe_tv;
use reovim_base::key_input::{SavedTypeahead, restore_typeahead, save_typeahead};

thread_local! {
    static USER_INPUT_STACK: core::cell::RefCell<Vec<SavedTypeahead>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

/// Vim's `vim_strsave_fnameescape(path, VSE_NONE)`.
pub fn fnameescape_bytes(path: &[u8], arabic: bool) -> Vec<u8> {
    let mut out = escape_bytes_with(path, b" \t\n*?[{`$\\%#'\"|!<", arabic);
    if matches!(out.first(), Some(b'>' | b'+')) || out == b"-" {
        out.insert(0, b'\\');
    }
    out
}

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

pub fn reovim_f_inputlist(args: &mut [Value], ret: &mut Value) {
    if args[0].kind != LIST {
        safe_tv::emit_string_error(c"E686: Argument of %s must be a List", c"inputlist()");
        return;
    }
    let mut mouse = false;
    // SAFETY: `args[0]` is a live `LIST` and message hooks are valid on the editor main thread.
    let selected = unsafe {
        funcs_retired::native::msg_ext_set_kind(reovim_base::message_kind::MessageKind::Confirm);
        funcs_retired::native::msg_start();
        let rows = crate::value::window::host::rows_val();
        reovim_base::editor_globals::set_msg_row(rows - 1);
        reovim_base::editor_globals::set_lines_left(rows);
        reovim_base::editor_globals::set_msg_scroll(1);
        funcs_retired::native::msg_clr_eos();
        let ui_messages = input_builtins_funcs_retired::reovim_evaluator_input_messages();
        // Showing a line can wait for a key, and a timer that runs meanwhile can change the list.
        let mut lines = ListWalk::new(&args[0]);
        while let Some(line) = lines
            .as_mut()
            .and_then(|lines| lines.step_to_new(OwnedValue::copy_of))
        {
            let mut buf = [0u8; 65];
            let text = safe_tv::get_string_buf(line.as_ref(), &mut buf).unwrap_or(c"");
            crate::message::msg_puts_bytes(text.to_bytes());
            if !ui_messages || !lines.as_ref().is_some_and(ListWalk::is_on_last) {
                funcs_retired::native::msg_putchar(10);
            }
        }
        let mut selected =
            funcs_retired::native::prompt_for_input(ptr::null_mut(), 0, false, &mut mouse);
        if mouse {
            selected = safe_tv::list_ref(&args[0]).map_or(0, List::len)
                - (reovim_base::editor_globals::cmdline_row()
                    - reovim_base::editor_globals::mouse_row());
        }
        selected
    };
    safe_tv::set_number(ret, i64::from(selected));
}

pub(crate) fn reovim_f_inputsave(_args: *mut Value, _ret: *mut Value) {
    let saved = save_typeahead();
    USER_INPUT_STACK.with(|stack| stack.borrow_mut().push(saved));
}

pub fn reovim_f_inputrestore(ret: &mut Value) {
    let popped = USER_INPUT_STACK.with(|stack| stack.borrow_mut().pop());
    let should_warn = popped.is_none() && reovim_base::option_values::VERBOSE.get() > 1;
    if popped.is_none() && !should_warn {
        return;
    }
    if let Some(saved) = popped {
        restore_typeahead(saved);
    } else {
        crate::message::verb_msg_cstr(c"called inputrestore() more often than inputsave()");
    }
    if should_warn {
        safe_tv::set_number(ret, 1);
    }
}

pub fn reovim_f_feedkeys(args: &mut [Value], _ret: &mut Value) {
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

pub fn reovim_f_fnameescape(args: &mut [Value], ret: &mut Value) {
    let mut buf = [0u8; 65];
    let path = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
    let escaped = fnameescape_bytes(path.to_bytes(), crate::value::mbyte::arabic_shaping());
    safe_tv::set_string_bytes(ret, &escaped);
}

#[path = "input_builtins_funcs_retired.rs"]
pub(crate) mod input_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::fnameescape_bytes;

    #[test]
    fn fnameescape_escapes_special_chars_and_leading_command_prefixes() {
        assert_eq!(fnameescape_bytes(b"", false), b"");
        assert_eq!(fnameescape_bytes(b"plain.txt", false), b"plain.txt");
        assert_eq!(
            fnameescape_bytes(b"a b\t\n*?[{`$\\#%#'\"|!<", false),
            b"a\\ b\\\t\\\n\\*\\?\\[\\{\\`\\$\\\\\\#\\%\\#\\'\\\"\\|\\!\\<"
        );
        assert_eq!(fnameescape_bytes(b">out", false), b"\\>out");
        assert_eq!(fnameescape_bytes(b"+cmd", false), b"\\+cmd");
        assert_eq!(fnameescape_bytes(b"-", false), b"\\-");
        assert_eq!(fnameescape_bytes(b"-file", false), b"-file");
    }
}
