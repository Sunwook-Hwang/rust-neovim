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

pub(crate) fn reovim_message_echo(command: &mut ExCommand) {
    let mut start = true;
    let mut clear = true;
    let mut context = EvalArg::parsing();
    if command.skip != 0 {
        reovim_base::editor_globals::add_emsg_skip(1);
    }
    // SAFETY: `command` is a live `ExCommand` from the ex dispatcher on the main thread.
    let empty_initial = unsafe {
        let mut arg = command.arg;
        let before = reovim_base::editor_globals::did_emsg();
        let called = hosts::called_emsg();
        reovim_fill_evalarg_from_eap(
            &mut context,
            ptr::from_mut(command).cast(),
            command.skip != 0,
        );
        while !is_ex_arg_end(*arg) && !reovim_base::editor_globals::got_int() {
            reovim_base::editor_globals::set_need_clr_eos(true);
            let previous = arg;
            let mut ret = userfunc::empty_value();
            let parsed = super::source::with_cursor(&mut arg, Some(&*command), |cursor| {
                super::eval1(
                    &super::EvaluatorFrame::new(),
                    cursor,
                    &mut ret,
                    Some(&mut context),
                )
            });
            if !parsed {
                if !safe_tv::is_aborting()
                    && reovim_base::editor_globals::did_emsg() == before
                    && hosts::called_emsg() == called
                {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        super::eval_host::invexpr(),
                        previous,
                    );
                }
                reovim_base::editor_globals::set_need_clr_eos(false);
                break;
            }
            reovim_base::editor_globals::set_need_clr_eos(false);
            if command.skip == 0 {
                if start {
                    start = false;
                    hosts::msg_ext_set_append(command.index == CMD_ECHON);
                    hosts::msg_ext_set_kind(c"echo".as_ptr().cast());
                    if command.index == CMD_ECHO {
                        if !reovim_base::editor_globals::msg_didout() {
                            hosts::msg_sb_eol();
                        }
                        hosts::msg_start();
                    }
                } else if command.index == CMD_ECHO {
                    hosts::msg_puts_hl(c" ".as_ptr().cast(), hosts::echo_hl_id_get(), false);
                }
                let text = parser::reovim_encode_tv2echo(&mut ret, ptr::null_mut());
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_message_multiline(
                    text.cast(),
                    hosts::echo_hl_id_get(),
                    true,
                    false,
                    &mut clear,
                );
                crate::allocation::xfree(text.cast());
            }
            safe_tv::clear_val(&mut ret);
            arg = crate::text::reovim_text_skipwhite(arg);
        }
        command.next = super::eval_host::next_command(arg);
        reovim_clear_evalarg(&mut context, ptr::from_mut(command).cast());
        is_ex_arg_end(*command.arg)
    };
    // SAFETY: Resets message append state and flushes/terminates echo output on the editor main thread.
    unsafe {
        hosts::msg_ext_set_append(false);
        if command.skip != 0 {
            reovim_base::editor_globals::add_emsg_skip(-1);
        } else {
            if hosts::reovim_message_has_messages() && empty_initial {
                hosts::reovim_message_empty();
            } else if clear {
                hosts::msg_clr_eos();
            }
            if command.index == CMD_ECHO {
                hosts::reovim_message_end();
            }
        }
    }
}

pub(crate) fn reovim_message_execute(command: &mut ExCommand) {
    let mut result = 1;
    let mut joined: Option<Vec<u8>> = None;
    if command.skip != 0 {
        reovim_base::editor_globals::add_emsg_skip(1);
    }
    // SAFETY: `command` is a live `ExCommand` from the ex dispatcher on the main thread.
    unsafe {
        let mut arg = command.arg;
        while !is_ex_arg_end(*arg) {
            let mut ret = userfunc::empty_value();
            result = reovim_eval1_emsg(&mut arg, &mut ret, ptr::from_mut(command).cast());
            if result == 0 {
                break;
            }
            if command.skip == 0 {
                let mut buffer = [0u8; 65];
                let out = joined.get_or_insert_with(Vec::new);
                if command.index == CMD_EXECUTE {
                    let bytes = ValueRef::from_value(&ret)
                        .str_bytes(&mut buffer)
                        .unwrap_or(b"");
                    if !out.is_empty() {
                        out.push(b' ');
                    }
                    out.extend_from_slice(bytes);
                } else {
                    let text = if ret.kind == STRING {
                        parser::reovim_encode_tv2echo(&mut ret, ptr::null_mut())
                    } else {
                        parser::reovim_encode_tv2string(&mut ret, ptr::null_mut())
                    };
                    let bytes = CStr::from_ptr(text.cast()).to_bytes();
                    if !out.is_empty() {
                        out.push(b' ');
                    }
                    out.extend_from_slice(bytes);
                    crate::allocation::xfree(text.cast());
                }
            }
            safe_tv::clear_val(&mut ret);
            arg = crate::text::reovim_text_skipwhite(arg);
        }
        if result != 0
            && let Some(mut out) = joined
        {
            out.push(0);
            let ptr = out.as_ptr();
            if command.index == CMD_ECHOMSG {
                hosts::msg_ext_set_kind(c"echomsg".as_ptr().cast());
                hosts::msg(ptr, hosts::echo_hl_id_get());
            } else if command.index == CMD_ECHOERR {
                let saved = reovim_base::editor_globals::did_emsg();
                hosts::reovim_message_error(ptr);
                if !reovim_base::editor_globals::force_abort() {
                    reovim_base::editor_globals::set_did_emsg(saved);
                }
            } else if command.index == CMD_EXECUTE {
                hosts::reovim_message_execute_line(ptr, ptr::from_mut(command).cast());
            }
        }
        command.next = super::eval_host::next_command(arg);
    }
    if command.skip != 0 {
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
