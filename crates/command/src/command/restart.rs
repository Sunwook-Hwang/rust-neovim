//! Restart argv filtering, RPC handoff and cleanup policy live in Rust.
use super::{
    dispatch::NativeModifiers, ex_docmd_retired::reovim_command_restart_ids, ranges::Exarg,
};
use crate::upcalls_l6_api::reovim_upcall_l6a_api_clear_error as api_clear_error;
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree, reovim_xmemdupz, reovim_xstrdup},
    decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString},
    garray::string_len,
    message::{FormatArg, emsg, semsg_fmt},
    upcalls_l6_ui::reovim_upcall_l6u_flush as ui_flush,
    value::expression::evaluator::direct::set_vim_var_string,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_features::ex_command::ExCommand;
fn restart_error(kind: i32, text: *const u8) {
    // SAFETY: Error strings are static NUL-terminated; `text` is valid when required by `kind`.
    unsafe {
        match kind {
            0 => {
                semsg_fmt(
                    c"E5201: Restart failed: +cmd did not quit server: %s"
                        .as_ptr()
                        .cast(),
                    &[FormatArg::Str(text)],
                );
            }
            1 => {
                emsg(c"cannot create a channel job".as_ptr().cast());
            }
            2 => {
                emsg(
                    c"restart failed: could not get listen address from new server"
                        .as_ptr()
                        .cast(),
                );
            }
            3 => {
                emsg(c"killing new nvim server failed".as_ptr().cast());
            }
            4 => {
                semsg_fmt(
                    c"couldn't resume listening on %s".as_ptr().cast(),
                    &[FormatArg::Str(text)],
                );
            }
            _ => {
                emsg(text);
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
const CHANNEL_PROCESS_OFFSET: usize = 32;

fn channel_id(channel: *mut c_void) -> u64 {
    // SAFETY: Caller supplies a live `Channel*` (`id: u64` at offset 0) on the editor main thread.
    unsafe { *channel.cast::<u64>() }
}
fn error() -> ApiError {
    ApiError {
        kind: -1,
        message: ptr::null_mut(),
    }
}
/// `:restart`: hands the argument and the `+cmd` to the session script.
fn restart_session(e: &ExCommand<'_>) {
    let mut err = error();
    // SAFETY: The argument and a non-null `+cmd` are NUL-terminated, and the error message is freed
    // once.
    unsafe {
        let mut args = [
            object_from_str(string_cstr(CStr::from_ptr(e.arg.cast()))),
            object_from_str(string_cstr(if e.do_ecmd_cmd.is_null() {
                c""
            } else {
                CStr::from_ptr(e.do_ecmd_cmd.cast())
            })),
        ];
        super::ex_docmd_retired::reovim_command_restart_session(array(&mut args), &mut err);
        if err.kind != -1 {
            restart_error(5, err.message);
        }
        api_clear_error((&raw mut err).cast());
    }
}
/// The exit reason, the command that quits and the command to run afterwards of `:restart!`.
/// `None` when the `+:::` form lacks its arguments, which is reported.
fn restart_commands(e: &ExCommand<'_>) -> Option<(*const u8, *mut u8, *mut u8)> {
    let empty = c"".as_ptr().cast_mut().cast();
    if e.do_ecmd_cmd.is_null() {
        return Some((
            c"restart!".as_ptr().cast(),
            c"qall".as_ptr().cast_mut().cast(),
            e.arg,
        ));
    }
    // SAFETY: `+cmd` is NUL-terminated. A split argument has `argc` writable words, each with a byte
    // after its length.
    unsafe {
        if CStr::from_ptr(e.do_ecmd_cmd.cast()).to_bytes() != b":::" {
            return Some((c"restart!".as_ptr().cast(), e.do_ecmd_cmd, e.arg));
        }
        if e.argc <= 1 {
            restart_error(0, e.do_ecmd_cmd);
            return None;
        }
        let quit = *e.args.add(1);
        *quit.add(*e.arglens.add(1)) = 0;
        let after = if e.argc > 2 { *e.args.add(2) } else { empty };
        Some((c"restart".as_ptr().cast(), quit, after))
    }
}
pub(crate) fn reovim_ex_restart(e: &mut ExCommand<'_>) {
    if e.forceit == 0 {
        restart_session(e);
        return;
    }
    let Some((reason, mut quit, after)) = restart_commands(e) else {
        return;
    };
    // SAFETY: `reason`, `quit` and `after` are NUL-terminated. The argument list, the UI channel
    // and the RPC replies are live until this function releases them.
    unsafe {
        let mut err = error();
        let no_ui = crate::command::ex_docmd_retired::ui_active() == 0;
        let executable = super::ex_docmd_retired::reovim_command_restart_executable();
        let list = super::ex_docmd_retired::reovim_command_restart_argv();
        let argc = (*list).len;
        let argv =
            reovim_xcalloc(argc as usize + 3, core::mem::size_of::<*mut u8>()).cast::<*mut u8>();
        let mut count = 0;
        let mut listen = ptr::null();
        let mut item = (*list).first;
        while !item.is_null() {
            let arg = super::ex_docmd_retired::tv_get_string(ptr::addr_of!((*item).value));
            let kind = if count == 0 {
                0
            } else {
                match CStr::from_ptr(arg.cast()).to_bytes() {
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
                if !(*item).next.is_null() {
                    let next = super::ex_docmd_retired::tv_get_string(ptr::addr_of!(
                        (*(*item).next).value
                    ));
                    if *next != b'-' {
                        item = (*item).next;
                    }
                }
                item = (*item).next;
                continue;
            }
            if kind == 3 {
                item = (*item).next; // Native requires a following scriptfile argument.
                item = (*item).next;
                continue;
            }
            if kind == 4 {
                let next = (*item).next;
                if !next.is_null() {
                    let address =
                        super::ex_docmd_retired::tv_get_string(ptr::addr_of!((*next).value));
                    if CStr::from_ptr(address.cast())
                        .to_bytes()
                        .iter()
                        .any(|c| matches!(c, b':' | b'/' | b'\\'))
                    {
                        listen = address;
                        if cfg!(windows) {
                            item = (*next).next;
                            continue;
                        }
                    }
                }
            }
            if kind != 5 {
                *argv.add(count) = reovim_xstrdup(arg);
                count += 1;
                if count == 1 {
                    *argv.add(count) = reovim_xstrdup(c"--embed".as_ptr().cast());
                    count += 1;
                    if no_ui {
                        *argv.add(count) = reovim_xstrdup(c"--headless".as_ptr().cast());
                        count += 1;
                    }
                }
            }
            item = (*item).next;
        }
        let mut listen_alloc = ptr::null_mut();
        let stopped = if cfg!(windows) {
            if listen.is_null() {
                let mut lua_error = error();
                let result =
                    super::ex_docmd_retired::reovim_command_restart_canonical(&mut lua_error);
                if lua_error.kind == -1 && result.kind == id(0) && result.data.string.size > 0 {
                    listen_alloc = reovim_xstrdup(result.data.string.data);
                    listen = listen_alloc;
                }
                let free_object: unsafe extern "C" fn(ApiObject) = core::mem::transmute(
                    super::ex_docmd_retired::reovim_api_direct_api_free_object as *const (),
                );
                free_object(result);
                api_clear_error((&mut lua_error as *mut ApiError).cast());
            }
            false
        } else {
            !listen.is_null() && super::ex_docmd_retired::server_stop(listen, true)
        };
        let environment = super::ex_docmd_retired::reovim_command_restart_environment();
        super::ex_docmd_retired::tv_dict_add_str(
            environment.cast(),
            c"__NVIM_STARTREASON".as_ptr().cast(),
            b"__NVIM_STARTREASON".len(),
            reason,
        );
        if cfg!(windows) {
            super::ex_docmd_retired::tv_dict_add_str(
                environment.cast(),
                c"__NVIM_RESTART_ALLOC_CONSOLE".as_ptr().cast(),
                b"__NVIM_RESTART_ALLOC_CONSOLE".len(),
                c"1".as_ptr().cast(),
            );
        }
        let mut status: i64 = 0;
        let channel = super::ex_docmd_retired::reovim_command_restart_job(
            argv,
            executable,
            environment,
            !cfg!(windows),
            &raw mut status,
        );
        if channel.is_null() {
            restart_error(1, ptr::null());
        } else {
            let mut arena = ptr::null_mut();
            'handoff: {
                let mut detach = [boolean(true)];
                super::ex_docmd_retired::rpc_send_call(
                    channel_id(channel),
                    c"nvim__chan_set_detach".as_ptr().cast(),
                    array(&mut detach),
                    &mut arena,
                    &mut err,
                );
                if err.kind != -1 {
                    break 'handoff;
                }
                super::ex_docmd_retired::arena_mem_free(arena);
                arena = ptr::null_mut();
                if *after != 0 {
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
                            value: object_from_str(string_cstr(CStr::from_ptr(after.cast()))),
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
                        channel_id(channel),
                        c"nvim_create_autocmd".as_ptr().cast(),
                        array(&mut args),
                        &mut arena,
                        &mut err,
                    );
                    if err.kind != -1 {
                        break 'handoff;
                    }
                    super::ex_docmd_retired::arena_mem_free(arena);
                    arena = ptr::null_mut();
                }
                let mut args = [object_from_str(string_cstr(c"servername"))];
                let result = super::ex_docmd_retired::rpc_send_call(
                    channel_id(channel),
                    c"nvim_get_vvar".as_ptr().cast(),
                    array(&mut args),
                    &mut arena,
                    &mut err,
                );
                if err.kind != -1 {
                    break 'handoff;
                }
                if result.kind != id(0) || result.data.string.size == 0 {
                    restart_error(2, ptr::null());
                    break 'handoff;
                }
                let address =
                    reovim_xmemdupz(result.data.string.data.cast(), result.data.string.size)
                        .cast::<u8>();
                super::ex_docmd_retired::arena_mem_free(arena);
                arena = ptr::null_mut();
                if cfg!(windows) && !listen.is_null() {
                    let mut params = [
                        object_from_str(string_cstr(CStr::from_ptr(listen.cast()))),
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
                        channel_id(channel),
                        c"nvim_exec_lua".as_ptr().cast(),
                        array(&mut args),
                        &mut arena,
                        &mut err,
                    );
                    if err.kind != -1 {
                        break 'handoff;
                    }
                    super::ex_docmd_retired::arena_mem_free(arena);
                    arena = ptr::null_mut();
                }
                super::ex_docmd_retired::ui_call_restart(string_cstr(CStr::from_ptr(
                    address.cast(),
                )));
                ui_flush();
                reovim_xfree(address.cast());
                set_vim_var_string(id(6), reason, -1);
                let mut quit_copy = ptr::null_mut();
                if (*super::ex_docmd_retired::ui_native::modifiers().cast::<NativeModifiers>())
                    .flags
                    & id(5)
                    != 0
                {
                    let len = string_len(quit);
                    quit_copy = crate::allocation::reovim_xmalloc(len + 9).cast::<u8>();
                    ptr::copy_nonoverlapping(b"confirm ".as_ptr(), quit_copy, 8);
                    ptr::copy_nonoverlapping(quit, quit_copy.add(8), len + 1);
                    quit = quit_copy;
                }
                super::ex_docmd_retired::reovim_api_direct_nvim_command(
                    string_cstr(CStr::from_ptr(quit.cast())),
                    &mut err,
                );
                if err.kind != -1 {
                    restart_error(5, err.message);
                    api_clear_error((&mut err as *mut ApiError).cast());
                } else if !reovim_base::editor_globals::exiting() {
                    restart_error(0, quit);
                }
                reovim_xfree(quit_copy.cast());
            }
            set_vim_var_string(id(6), ptr::null(), -1);
            if err.kind != -1 {
                restart_error(5, err.message);
                api_clear_error((&mut err as *mut ApiError).cast());
            }
            super::ex_docmd_retired::arena_mem_free(arena);
            arena = ptr::null_mut();
            if !cfg!(windows) {
                let mut args = [object_from_str(string_cstr(c"chanclose(v:stderr)"))];
                super::ex_docmd_retired::rpc_send_call(
                    channel_id(channel),
                    c"nvim_eval".as_ptr().cast(),
                    array(&mut args),
                    &mut arena,
                    &mut err,
                );
                api_clear_error((&mut err as *mut ApiError).cast());
                super::ex_docmd_retired::arena_mem_free(arena);
            }
            let process = channel.cast::<u8>().add(CHANNEL_PROCESS_OFFSET).cast();
            super::ex_docmd_retired::proc_stop(process);
            if super::ex_docmd_retired::proc_wait(process, -1, ptr::null_mut()) < 0 {
                restart_error(3, ptr::null());
            }
        }
        if stopped && super::ex_docmd_retired::server_start(listen) != 0 {
            restart_error(4, listen);
        }
        if cfg!(windows) {
            reovim_xfree(listen_alloc.cast());
        }
    }
}
