//! Execute output capture saves and restores state across nested commands.
use super::*;
use crate::message::capture::Capture;
use crate::upcalls_l4_eval::reovim_upcall_l4e_run_lines;

/// `DOCMD_NOWAIT | DOCMD_VERBOSE | DOCMD_REPEAT | DOCMD_KEYTYPED`.
pub(super) const LIST_FLAGS: i32 = 0x02 | 0x01 | 0x04 | 0x08;

/// `execute()`, and `win_execute()` after its first argument: runs the command or the List of commands
/// in `args[0]` and returns their messages. `args[1]` says whether they are silent.
pub fn reovim_f_execute(args: &mut [Value], ret: &mut Value) {
    if safe_tv::is_secure() {
        return;
    }
    let saved_message = reovim_base::editor_globals::msg_silent();
    let saved_no_redirect = reovim_base::editor_globals::emsg_noredir();
    let saved_column = reovim_base::editor_globals::msg_col();
    let saved_error = reovim_base::editor_globals::emsg_silent();
    let saved_redirect = reovim_base::editor_globals::redir_off();
    let mut echo = false;
    if let Some(silent) = args.get(1) {
        let mut buf = [0u8; 65];
        let Some(mode) = safe_tv::get_string_buf(silent, &mut buf) else {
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
    let capture = Capture::start();
    reovim_base::editor_globals::set_redir_off(false);
    if !echo {
        reovim_base::editor_globals::set_msg_col(0);
    }
    let input = &args[0];
    if input.kind() != LIST {
        let mut buf = [0u8; 65];
        let command = safe_tv::get_string_buf(input, &mut buf).unwrap_or(c"");
        funcs_retired::native::do_cmdline_cmd(command);
    } else if input.as_list().is_some() {
        let source = ListSource {
            lines: RefCell::new(ListWalk::new(input)),
        };
        reovim_upcall_l4e_run_lines(None, Some(&source), LIST_FLAGS);
    }
    reovim_base::editor_globals::set_msg_silent(saved_message);
    reovim_base::editor_globals::set_emsg_silent(saved_error);
    reovim_base::editor_globals::set_emsg_noredir(saved_no_redirect);
    reovim_base::editor_globals::set_redir_off(saved_redirect);
    reovim_base::editor_globals::set_msg_col(if echo { 0 } else { saved_column });
    safe_tv::set_string_bytes(ret, &capture.finish());
}
