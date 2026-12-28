//! Restart argv filtering, RPC handoff and cleanup policy live in Rust.
use super::ex_docmd_retired::reovim_command_restart_ids;
use crate::script::api_own::OwnedError;
use crate::script::api_value::{ApiValue, string_bytes};
use crate::{
    decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString},
    message::{FormatArg, emsg_cstr, semsg_fmt},
    upcalls_l6_ui::reovim_upcall_l6u_flush as ui_flush,
    value::{ValueRef, expression::evaluator::vars::set_vim_string},
};
use core::ffi::CStr;
use reovim_features::ex_command::ExCommand;
use std::ffi::CString;
fn restart_error(kind: i32, text: FormatArg<'_>) {
    match kind {
        0 => {
            semsg_fmt(
                c"E5201: Restart failed: +cmd did not quit server: %s",
                &[text],
            );
        }
        1 => {
            emsg_cstr(c"cannot create a channel job");
        }
        2 => {
            emsg_cstr(c"restart failed: could not get listen address from new server");
        }
        3 => {
            emsg_cstr(c"killing new nvim server failed");
        }
        4 => {
            semsg_fmt(c"couldn't resume listening on %s", &[text]);
        }
        _ => {
            if let FormatArg::Str(text) = text {
                emsg_cstr(text);
            }
        }
    }
}
fn id(i: usize) -> i32 {
    reovim_command_restart_ids[i]
}
fn string_cstr(text: &CStr) -> ApiString {
    ApiString {
        data: text.as_ptr().cast_mut().cast(),
        size: text.to_bytes().len(),
    }
}
fn object_from_str(s: ApiString) -> ApiObject {
    ApiObject {
        kind: id(0),
        data: ApiData { string: s },
    }
}
fn boolean(value: bool) -> ApiObject {
    ApiObject {
        kind: id(1),
        data: ApiData { boolean: value },
    }
}
fn array(items: &mut [ApiObject]) -> ApiArray {
    ApiArray {
        size: items.len(),
        capacity: items.len(),
        items: items.as_mut_ptr(),
    }
}
/// `:restart`: hands the argument and the `+cmd` to the session script.
fn restart_session(e: &ExCommand<'_>) {
    let mut err = OwnedError::default();
    let args = [
        object_from_str(string_cstr(e.arg_cstr())),
        object_from_str(string_cstr(e.plus_cmd().unwrap_or(c""))),
    ];
    super::ex_docmd_retired::reovim_command_restart_session(&args, err.slot());
    if let Some(msg) = err.message() {
        restart_error(5, FormatArg::Str(msg));
    }
}
/// The exit reason, the command that quits and the command to run afterwards of `:restart!`.
/// `None` when the `+:::` form lacks its arguments, which is reported.
fn restart_commands(e: &ExCommand<'_>) -> Option<(&'static CStr, CString, CString)> {
    let Some(command) = e.plus_cmd() else {
        return Some((c"restart!", c"qall".to_owned(), e.arg_cstr().to_owned()));
    };
    if command != c":::" {
        return Some((c"restart!", command.to_owned(), e.arg_cstr().to_owned()));
    }
    let words = e.words().map_or(0, |words| words.len());
    if words <= 1 {
        restart_error(0, FormatArg::Str(command));
        return None;
    }
    // The words after the first two are one command, up to the end of the line.
    let after = (words > 2).then(|| e.text_from_word(2).to_owned());
    let quit = e.text_from_word(1).to_bytes();
    let len = e
        .words()
        .and_then(|mut words| words.nth(1))
        .map_or(0, <[u8]>::len);
    let quit = CString::new(&quit[..len.min(quit.len())]).unwrap_or_default();
    Some((c"restart", quit, after.unwrap_or_default()))
}
pub(crate) fn reovim_ex_restart(e: &mut ExCommand<'_>) {
    if e.forceit == 0 {
        restart_session(e);
        return;
    }
    let Some((reason, quit, after)) = restart_commands(e) else {
        return;
    };
    let mut err = OwnedError::default();
    let no_ui = crate::command::ex_docmd_retired::ui_active() == 0;
    let executable = super::ex_docmd_retired::reovim_command_restart_executable();
    let list = super::ex_docmd_retired::reovim_command_restart_argv();
    let mut argv: Vec<CString> = Vec::new();
    let mut listen: Option<CString> = None;
    let mut at = 0;
    let mut numbuf = [0u8; 65];
    while let Some(value) = list.as_deref().and_then(|l| l.items.get(at)) {
        let arg = ValueRef::from_value(value)
            .str_bytes(&mut numbuf)
            .unwrap_or(b"");
        let kind = if argv.is_empty() {
            0
        } else {
            match arg {
                b"--" => 1,
                b"-S" => 2,
                b"-s" => 3,
                b"--listen" => 4,
                b"--embed" | b"--headless" | b"-" => 5,
                _ => 0,
            }
        };
        if kind == 1 {
            break;
        }
        if kind == 2 {
            // A name of a session that follows goes with it.
            at += 1;
            let mut next_buf = [0u8; 65];
            if let Some(next) = list.as_deref().and_then(|l| l.items.get(at))
                && ValueRef::from_value(next)
                    .str_bytes(&mut next_buf)
                    .and_then(|s| s.first().copied())
                    != Some(b'-')
            {
                at += 1;
            }
            continue;
        }
        if kind == 3 {
            at += 2; // Native requires a following scriptfile argument.
            continue;
        }
        if kind == 4
            && let Some(next) = list.as_deref().and_then(|l| l.items.get(at + 1))
        {
            let mut next_buf = [0u8; 65];
            let address = ValueRef::from_value(next)
                .str_bytes(&mut next_buf)
                .unwrap_or(b"");
            if address.iter().any(|c| matches!(c, b':' | b'/' | b'\\')) {
                listen = Some(CString::new(address).unwrap_or_default());
                if cfg!(windows) {
                    at += 2;
                    continue;
                }
            }
        }
        if kind != 5 {
            argv.push(CString::new(arg).unwrap_or_default());
            if argv.len() == 1 {
                argv.push(c"--embed".to_owned());
                if no_ui {
                    argv.push(c"--headless".to_owned());
                }
            }
        }
        at += 1;
    }
    let stopped = if cfg!(windows) {
        if listen.is_none() {
            let mut lua_error = OwnedError::default();
            let result =
                super::ex_docmd_retired::reovim_command_restart_canonical(lua_error.slot());
            if !lua_error.has_error()
                && let Some(ApiValue::String(text)) = ApiValue::decode(result.get())
                && text.size > 0
            {
                let bytes = string_bytes(text);
                let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                listen = CString::new(&bytes[..end]).ok();
            }
        }
        false
    } else {
        listen
            .as_deref()
            .is_some_and(|addr| super::ex_docmd_retired::server_stop(addr, true))
    };
    let mut variables = super::ex_docmd_retired::reovim_command_restart_environment();
    variables.add_text(b"__NVIM_STARTREASON", Some(reason));
    if cfg!(windows) {
        variables.add_bytes(b"__NVIM_RESTART_ALLOC_CONSOLE", b"1");
    }
    let channel = super::ex_docmd_retired::reovim_command_restart_job(
        argv,
        executable,
        variables,
        !cfg!(windows),
    );
    if let Some(channel) = channel {
        let process = crate::event::channel::facts(channel).and_then(|job| job.process);
        let mut arena = crate::allocation::Arena::new();
        'handoff: {
            let mut detach = [boolean(true)];
            super::ex_docmd_retired::rpc_send_call(
                channel,
                Some(c"nvim__chan_set_detach"),
                &mut detach,
                &mut arena,
                err.slot(),
            );
            if err.has_error() {
                break 'handoff;
            }
            if !after.is_empty() {
                let mut options = [
                    ApiPair {
                        key: string_cstr(c"once"),
                        value: boolean(true),
                    },
                    ApiPair {
                        key: string_cstr(c"nested"),
                        value: boolean(true),
                    },
                    ApiPair {
                        key: string_cstr(c"command"),
                        value: object_from_str(string_cstr(&after)),
                    },
                ];
                let mut args = [
                    object_from_str(string_cstr(c"UIEnter")),
                    ApiObject {
                        kind: id(2),
                        data: ApiData {
                            dict: ApiDict {
                                size: options.len(),
                                capacity: options.len(),
                                items: options.as_mut_ptr(),
                            },
                        },
                    },
                ];
                super::ex_docmd_retired::rpc_send_call(
                    channel,
                    Some(c"nvim_create_autocmd"),
                    &mut args,
                    &mut arena,
                    err.slot(),
                );
                if err.has_error() {
                    break 'handoff;
                }
            }
            let mut args = [object_from_str(string_cstr(c"servername"))];
            let result = super::ex_docmd_retired::rpc_send_call(
                channel,
                Some(c"nvim_get_vvar"),
                &mut args,
                &mut arena,
                err.slot(),
            );
            if err.has_error() {
                break 'handoff;
            }
            let Some(ApiValue::String(text)) = ApiValue::decode(&result) else {
                restart_error(2, FormatArg::Null);
                break 'handoff;
            };
            let addr_bytes = string_bytes(text);
            if addr_bytes.is_empty() {
                restart_error(2, FormatArg::Null);
                break 'handoff;
            }
            let end = addr_bytes
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(addr_bytes.len());
            let address = CString::new(&addr_bytes[..end]).unwrap_or_default();
            if cfg!(windows)
                && let Some(listen) = listen.as_deref()
            {
                let mut params = [
                    object_from_str(string_cstr(listen)),
                    ApiObject {
                        kind: id(4),
                        data: ApiData {
                            integer: crate::command::ex_docmd_retired::ui_active() as i64,
                        },
                    },
                ];
                let mut args = [
                    object_from_str(string_cstr(
                        c"return require('vim._core.server').rebind_after_restart(...)",
                    )),
                    ApiObject {
                        kind: id(3),
                        data: ApiData {
                            array: array(&mut params),
                        },
                    },
                ];
                super::ex_docmd_retired::rpc_send_call(
                    channel,
                    Some(c"nvim_exec_lua"),
                    &mut args,
                    &mut arena,
                    err.slot(),
                );
                if err.has_error() {
                    break 'handoff;
                }
            }
            super::ex_docmd_retired::ui_call_restart(&address);
            ui_flush();
            set_vim_string(id(6), Some(reason.to_bytes()));
            let quit = if reovim_base::live_state::command_modifiers() & id(5) != 0 {
                let mut prefixed = Vec::with_capacity(quit.as_bytes().len() + 8);
                prefixed.extend_from_slice(b"confirm ");
                prefixed.extend_from_slice(quit.as_bytes());
                CString::new(prefixed).unwrap_or(quit)
            } else {
                quit
            };
            let mut cmd_err = OwnedError::default();
            super::ex_docmd_retired::reovim_api_direct_nvim_command(&quit, cmd_err.slot());
            if let Some(msg) = cmd_err.message() {
                restart_error(5, FormatArg::Str(msg));
            } else if !reovim_base::editor_globals::exiting() {
                restart_error(0, FormatArg::Str(&quit));
            }
        }
        set_vim_string(id(6), None);
        if let Some(msg) = err.message() {
            restart_error(5, FormatArg::Str(msg));
        }
        if !cfg!(windows) {
            let mut close_err = OwnedError::default();
            let mut args = [object_from_str(string_cstr(c"chanclose(v:stderr)"))];
            super::ex_docmd_retired::rpc_send_call(
                channel,
                Some(c"nvim_eval"),
                &mut args,
                &mut arena,
                close_err.slot(),
            );
        }
        crate::event::proc::stop(process);
        if crate::event::proc::wait(process, -1, None) < 0 {
            restart_error(3, FormatArg::Null);
        }
    } else {
        restart_error(1, FormatArg::Null);
    }
    if stopped
        && let Some(listen) = listen.as_deref()
        && super::ex_docmd_retired::server_start(Some(listen)) != 0
    {
        restart_error(4, FormatArg::Str(listen));
    }
}
