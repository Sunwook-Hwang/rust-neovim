//! Echo and execute evaluation retain message ordering around reentrant expressions.
use super::retired::hosts;
use super::*;
use crate::value::ValueRef;
use crate::value::expression::safe_tv;
use core::ffi::CStr;
use userfunc::ExCommand;

pub type MessageHost = u8;

/// `CMD_echo`, `CMD_echon`, `CMD_execute`, `CMD_echomsg`, `CMD_echoerr`.
const CMD_ECHO: i32 = 135;
const CMD_ECHON: i32 = 139;
const CMD_EXECUTE: i32 = 151;
const CMD_ECHOMSG: i32 = 138;
const CMD_ECHOERR: i32 = 136;

/// Pure Safe Rust check for ex-command argument terminators (`'\0'`, `'|'`, `'\n'`).
#[inline]
pub(crate) const fn is_ex_arg_end(byte: u8) -> bool {
    matches!(byte, 0 | b'|' | b'\n')
}

/// Sets where the next command starts once the argument is read up to `end`.
fn finish_command(command: &mut ExCommand, end: usize) {
    // SAFETY: `end` is where reading stopped, at most at the NUL of the argument.
    command.next = unsafe { super::eval_host::next_command(command.arg.add(end)) };
}

/// Shows one value of `:echo` or `:echon`.
fn echo_value(value: &mut Value, first: bool, with_spaces: bool, clear: &mut bool) {
    let text = parser::encode_owned(value, true);
    // SAFETY: the message functions run on the main thread and copy the NUL-terminated texts.
    unsafe {
        if first {
            hosts::msg_ext_set_append(!with_spaces);
            hosts::msg_ext_set_kind(c"echo".as_ptr().cast());
            if with_spaces {
                if !reovim_base::editor_globals::msg_didout() {
                    hosts::msg_sb_eol();
                }
                hosts::msg_start();
            }
        } else if with_spaces {
            hosts::msg_puts_hl(c" ".as_ptr().cast(), hosts::echo_hl_id_get(), false);
        }
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_message_multiline(
            text.as_ptr(),
            hosts::echo_hl_id_get(),
            true,
            false,
            clear,
        );
    }
}

pub(crate) fn reovim_message_echo(command: &mut ExCommand) {
    let skip = command.skip != 0;
    let with_spaces = command.index == CMD_ECHO;
    let (mut first, mut clear) = (true, true);
    if skip {
        reovim_base::editor_globals::add_emsg_skip(1);
    }
    let frame = EvaluatorFrame::new();
    let before = ReportedErrors::now();
    let mut cursor = Cursor::new(command_argument(command));
    let empty = is_ex_arg_end(cursor.peek());
    while !is_ex_arg_end(cursor.peek()) && !reovim_base::editor_globals::got_int() {
        reovim_base::editor_globals::set_need_clr_eos(true);
        let mut ret = userfunc::empty_value();
        let parsed = eval1_reporting(&frame, &mut cursor, &mut ret, !skip, before);
        reovim_base::editor_globals::set_need_clr_eos(false);
        if !parsed {
            break;
        }
        if !skip {
            echo_value(&mut ret, first, with_spaces, &mut clear);
            first = false;
        }
        safe_tv::clear_val(&mut ret);
        cursor.skip_white();
    }
    let end = cursor.pos();
    finish_command(command, end);
    // SAFETY: Resets message append state and flushes/terminates echo output on the editor main thread.
    unsafe {
        hosts::msg_ext_set_append(false);
        if skip {
            reovim_base::editor_globals::add_emsg_skip(-1);
        } else {
            if hosts::reovim_message_has_messages() && empty {
                hosts::reovim_message_empty();
            } else if clear {
                hosts::msg_clr_eos();
            }
            if with_spaces {
                hosts::reovim_message_end();
            }
        }
    }
}

/// What `:execute`, `:echomsg` or `:echoerr` does with its joined values.
fn run_joined(command: &mut ExCommand, text: &CStr) {
    let ptr = text.as_ptr().cast();
    // SAFETY: `text` is NUL-terminated and `command` the live command, on the main thread.
    unsafe {
        match command.index {
            CMD_ECHOMSG => {
                hosts::msg_ext_set_kind(c"echomsg".as_ptr().cast());
                hosts::msg(ptr, hosts::echo_hl_id_get());
            }
            CMD_ECHOERR => {
                let saved = reovim_base::editor_globals::did_emsg();
                hosts::reovim_message_error(ptr);
                if !reovim_base::editor_globals::force_abort() {
                    reovim_base::editor_globals::set_did_emsg(saved);
                }
            }
            CMD_EXECUTE => {
                hosts::reovim_message_execute_line(ptr, ptr::from_mut(command).cast());
            }
            _ => {}
        }
    }
}

pub(crate) fn reovim_message_execute(command: &mut ExCommand) {
    let skip = command.skip != 0;
    let mut joined: Option<Vec<u8>> = None;
    if skip {
        reovim_base::editor_globals::add_emsg_skip(1);
    }
    let frame = EvaluatorFrame::new();
    let mut cursor = Cursor::new(command_argument(command));
    let mut parsed = true;
    while !is_ex_arg_end(cursor.peek()) {
        let mut ret = userfunc::empty_value();
        let before = ReportedErrors::now();
        parsed = eval1_reporting(&frame, &mut cursor, &mut ret, !skip, before);
        if !parsed {
            break;
        }
        if !skip {
            let out = joined.get_or_insert_with(Vec::new);
            if !out.is_empty() {
                out.push(b' ');
            }
            if command.index == CMD_EXECUTE {
                let mut buffer = [0u8; 65];
                let bytes = ValueRef::from_value(&ret).str_bytes(&mut buffer);
                out.extend_from_slice(bytes.unwrap_or(b""));
            } else {
                let echo = ret.kind == STRING;
                let text = parser::encode_owned(&mut ret, echo);
                out.extend_from_slice(text.as_cstr().map_or(b"", CStr::to_bytes));
            }
        }
        safe_tv::clear_val(&mut ret);
        cursor.skip_white();
    }
    let end = cursor.pos();
    if parsed && let Some(mut out) = joined {
        out.push(0);
        if let Ok(text) = CStr::from_bytes_until_nul(&out) {
            run_joined(command, text);
        }
    }
    finish_command(command, end);
    if skip {
        reovim_base::editor_globals::add_emsg_skip(-1);
    }
}

pub(crate) fn reovim_message_highlight(command: &ExCommand) {
    // SAFETY: `command` is a live `ExCommand` passed by the ex dispatcher on the main thread.
    unsafe {
        hosts::echo_hl_id_set(crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_name2id(
            command.arg,
        ));
    }
}

#[inline]
pub(crate) fn get_echo_hl_id() -> i32 {
    hosts::echo_hl_id_get()
}

pub(crate) fn last_set_msg(context: parser::ScriptContext) {
    if context.id == 0 {
        return;
    }
    reovim_base::editor_globals::set_msg_ext_skip_verbose(true);
    // SAFETY: Runtime message and script-name helpers are invoked on the main thread.
    unsafe {
        hosts::verbose_enter();
        let mut free = false;
        let text = hosts::get_scriptname(context, &mut free);
        hosts::msg_puts(crate::value::typval_retired::reovim_value_translate(
            c"\n\tLast set from ".as_ptr().cast(),
        ));
        hosts::msg_puts(text);
        if context.line > 0 {
            hosts::msg_puts(crate::value::typval_retired::reovim_value_translate(
                c" line ".as_ptr().cast(),
            ));
            hosts::msg_outnum(context.line);
        } else if hosts::script_is_lua(context.id) {
            hosts::msg_puts(crate::value::typval_retired::reovim_value_translate(
                c" (run Nvim with -V1 for more details)".as_ptr().cast(),
            ));
        }
        if free {
            crate::allocation::xfree(text.cast());
        }
        hosts::verbose_leave();
    }
}

pub extern "C" fn reovim_message_last_set(
    _host: *const MessageHost,
    context: parser::ScriptContext,
) {
    last_set_msg(context);
}

#[cfg(test)]
mod tests {
    use super::is_ex_arg_end;

    #[test]
    fn is_ex_arg_end_detects_ex_command_delimiters() {
        assert!(is_ex_arg_end(0));
        assert!(is_ex_arg_end(b'|'));
        assert!(is_ex_arg_end(b'\n'));
        assert!(!is_ex_arg_end(b' '));
        assert!(!is_ex_arg_end(b'a'));
    }
}
