//! Restart argv filtering, RPC handoff and cleanup policy live in Rust.
use super::{dispatch::NativeModifiers, ranges::Exarg, ui::UiCommandHost};
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree, reovim_xmemdupz, reovim_xstrdup},
    api::helpers::api_clear_error,
    decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString},
    garray::string_len,
    message::{FormatArg, emsg, semsg_fmt},
    ui::ui_flush,
    value::{List, Value, expression::evaluator::direct::set_vim_var_string},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
pub struct RestartHost {
    pub ui: *const UiCommandHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub windows: bool,
    pub session: unsafe extern "C-unwind" fn(ApiArray, *mut ApiError),
    pub canonical: unsafe extern "C-unwind" fn(*mut ApiError) -> ApiObject,
    pub free_object: unsafe extern "C" fn(ApiObject),
    pub executable: unsafe extern "C" fn() -> *const u8,
    pub argv: unsafe extern "C" fn() -> *const List,
    pub string: unsafe extern "C" fn(*const Value) -> *const u8,
    pub server_stop: unsafe extern "C-unwind" fn(*const u8, bool) -> bool,
    pub server_start: unsafe extern "C-unwind" fn(*const u8) -> i32,
    pub environment: unsafe extern "C" fn() -> *mut c_void,
    pub add_environment: unsafe extern "C" fn(*mut c_void, *const u8, usize, *const u8) -> i32,
    pub start_job: unsafe extern "C-unwind" fn(
        *mut *mut u8,
        *const u8,
        *mut c_void,
        bool,
        *mut i64,
    ) -> *mut c_void,
    pub rpc: unsafe extern "C-unwind" fn(
        u64,
        *const u8,
        ApiArray,
        *mut *mut c_void,
        *mut ApiError,
    ) -> ApiObject,
    pub free_arena: unsafe extern "C" fn(*mut c_void),
    pub restart_ui: unsafe extern "C-unwind" fn(ApiString),
    pub command: unsafe extern "C-unwind" fn(ApiString, *mut ApiError),
    pub stop: unsafe extern "C" fn(*mut c_void),
    pub wait: unsafe extern "C-unwind" fn(*mut c_void, i32, *mut c_void) -> i32,
}
unsafe fn restart_error(kind: i32, text: *const u8) {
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
unsafe fn id(h: &RestartHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn string(text: *const u8) -> ApiString {
    unsafe {
        ApiString {
            data: text.cast_mut(),
            size: string_len(text),
        }
    }
}
unsafe fn object(text: *const u8, h: &RestartHost) -> ApiObject {
    unsafe {
        ApiObject {
            kind: id(h, 0),
            data: ApiData {
                string: string(text),
            },
        }
    }
}
unsafe fn boolean(value: bool, h: &RestartHost) -> ApiObject {
    unsafe {
        ApiObject {
            kind: id(h, 1),
            data: ApiData { boolean: value },
        }
    }
}
fn array(items: &mut [ApiObject]) -> ApiArray {
    ApiArray {
        size: items.len(),
        capacity: items.len(),
        items: items.as_mut_ptr(),
    }
}
unsafe fn equal(text: *const u8, target: &[u8]) -> bool {
    unsafe { CStr::from_ptr(text.cast()).to_bytes() == target }
}
unsafe fn channel_id(channel: *mut c_void, h: &RestartHost) -> u64 {
    unsafe { *channel.cast::<u8>().add(*h.offsets).cast::<u64>() }
}
unsafe fn error() -> ApiError {
    ApiError {
        kind: -1,
        message: ptr::null_mut(),
    }
}
/// # Safety
/// Native RPC/Lua callbacks own their returned arenas and may reenter. Only active Object union fields are read; argv ownership transfers to job_start.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_restart(e: *mut Exarg, host: *const RestartHost) {
    unsafe {
        let h = &*host;
        let ui = &*h.ui;
        let alloc = (*(*(*ui.range).lookup).arguments).allocation;
        let mut err = error();
        if (*e).forceit == 0 {
            let mut args = [
                object((*e).arg, h),
                object(
                    if (*e).do_ecmd_cmd.is_null() {
                        c"".as_ptr().cast()
                    } else {
                        (*e).do_ecmd_cmd
                    },
                    h,
                ),
            ];
            (h.session)(array(&mut args), &mut err);
            if err.kind != -1 {
                restart_error(5, err.message);
            }
            api_clear_error((&mut err as *mut ApiError).cast());
            return;
        }
        let mut reason = c"restart!".as_ptr().cast::<u8>();
        let mut quit = if (*e).do_ecmd_cmd.is_null() {
            c"qall".as_ptr().cast_mut().cast()
        } else {
            (*e).do_ecmd_cmd
        };
        let mut after = (*e).arg;
        if equal(quit, b":::") {
            reason = c"restart".as_ptr().cast();
            if (*e).argc > 1 {
                *(*(*e).args.add(1)).add(*(*e).arglens.add(1)) = 0;
                quit = *(*e).args.add(1);
                after = if (*e).argc > 2 {
                    *(*e).args.add(2)
                } else {
                    c"".as_ptr().cast_mut().cast()
                };
            } else {
                restart_error(0, quit);
                return;
            }
        }
        let no_ui = (ui.active)() == 0;
        let executable = (h.executable)();
        let list = (h.argv)();
        let argc = (*list).len;
        let argv = reovim_xcalloc(argc as usize + 3, core::mem::size_of::<*mut u8>(), alloc)
            .cast::<*mut u8>();
        let mut count = 0;
        let mut listen = ptr::null();
        let mut item = (*list).first;
        while !item.is_null() {
            let arg = (h.string)(ptr::addr_of!((*item).value));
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
                    let next = (h.string)(ptr::addr_of!((*(*item).next).value));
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
                    let address = (h.string)(ptr::addr_of!((*next).value));
                    if CStr::from_ptr(address.cast())
                        .to_bytes()
                        .iter()
                        .any(|c| matches!(c, b':' | b'/' | b'\\'))
                    {
                        listen = address;
                        if h.windows {
                            item = (*next).next;
                            continue;
                        }
                    }
                }
            }
            if kind != 5 {
                *argv.add(count) = reovim_xstrdup(arg, alloc);
                count += 1;
                if count == 1 {
                    *argv.add(count) = reovim_xstrdup(c"--embed".as_ptr().cast(), alloc);
                    count += 1;
                    if no_ui {
                        *argv.add(count) = reovim_xstrdup(c"--headless".as_ptr().cast(), alloc);
                        count += 1;
                    }
                }
            }
            item = (*item).next;
        }
        let mut listen_alloc = ptr::null_mut();
        let stopped = if h.windows {
            if listen.is_null() {
                let mut lua_error = error();
                let result = (h.canonical)(&mut lua_error);
                if lua_error.kind == -1 && result.kind == id(h, 0) && result.data.string.size > 0 {
                    listen_alloc = reovim_xstrdup(result.data.string.data, alloc);
                    listen = listen_alloc;
                }
                (h.free_object)(result);
                api_clear_error((&mut lua_error as *mut ApiError).cast());
            }
            false
        } else {
            !listen.is_null() && (h.server_stop)(listen, true)
        };
        let environment = (h.environment)();
        (h.add_environment)(
            environment,
            c"__NVIM_STARTREASON".as_ptr().cast(),
            b"__NVIM_STARTREASON".len(),
            reason,
        );
        if h.windows {
            (h.add_environment)(
                environment,
                c"__NVIM_RESTART_ALLOC_CONSOLE".as_ptr().cast(),
                b"__NVIM_RESTART_ALLOC_CONSOLE".len(),
                c"1".as_ptr().cast(),
            );
        }
        let mut status = core::mem::MaybeUninit::<i64>::uninit();
        let channel = (h.start_job)(
            argv,
            executable,
            environment,
            !h.windows,
            status.as_mut_ptr(),
        );
        if channel.is_null() {
            restart_error(1, ptr::null());
        } else {
            let mut arena = ptr::null_mut();
            'handoff: {
                let mut detach = [boolean(true, h)];
                (h.rpc)(
                    channel_id(channel, h),
                    c"nvim__chan_set_detach".as_ptr().cast(),
                    array(&mut detach),
                    &mut arena,
                    &mut err,
                );
                if err.kind != -1 {
                    break 'handoff;
                }
                (h.free_arena)(arena);
                arena = ptr::null_mut();
                if *after != 0 {
                    let mut options = [
                        ApiPair {
                            key: string(c"once".as_ptr().cast()),
                            value: boolean(true, h),
                        },
                        ApiPair {
                            key: string(c"nested".as_ptr().cast()),
                            value: boolean(true, h),
                        },
                        ApiPair {
                            key: string(c"command".as_ptr().cast()),
                            value: object(after, h),
                        },
                    ];
                    let mut args = [
                        object(c"UIEnter".as_ptr().cast(), h),
                        ApiObject {
                            kind: id(h, 2),
                            data: ApiData {
                                dict: ApiDict {
                                    size: options.len(),
                                    capacity: options.len(),
                                    items: options.as_mut_ptr(),
                                },
                            },
                        },
                    ];
                    (h.rpc)(
                        channel_id(channel, h),
                        c"nvim_create_autocmd".as_ptr().cast(),
                        array(&mut args),
                        &mut arena,
                        &mut err,
                    );
                    if err.kind != -1 {
                        break 'handoff;
                    }
                    (h.free_arena)(arena);
                    arena = ptr::null_mut();
                }
                let mut args = [object(c"servername".as_ptr().cast(), h)];
                let result = (h.rpc)(
                    channel_id(channel, h),
                    c"nvim_get_vvar".as_ptr().cast(),
                    array(&mut args),
                    &mut arena,
                    &mut err,
                );
                if err.kind != -1 {
                    break 'handoff;
                }
                if result.kind != id(h, 0) || result.data.string.size == 0 {
                    restart_error(2, ptr::null());
                    break 'handoff;
                }
                let address = reovim_xmemdupz(
                    result.data.string.data.cast(),
                    result.data.string.size,
                    alloc,
                )
                .cast::<u8>();
                (h.free_arena)(arena);
                arena = ptr::null_mut();
                if h.windows && !listen.is_null() {
                    let mut params = [
                        object(listen, h),
                        ApiObject {
                            kind: id(h, 4),
                            data: ApiData {
                                integer: (ui.active)() as i64,
                            },
                        },
                    ];
                    let mut args = [
                        object(
                            c"return require('vim._core.server').rebind_after_restart(...)"
                                .as_ptr()
                                .cast(),
                            h,
                        ),
                        ApiObject {
                            kind: id(h, 3),
                            data: ApiData {
                                array: array(&mut params),
                            },
                        },
                    ];
                    (h.rpc)(
                        channel_id(channel, h),
                        c"nvim_exec_lua".as_ptr().cast(),
                        array(&mut args),
                        &mut arena,
                        &mut err,
                    );
                    if err.kind != -1 {
                        break 'handoff;
                    }
                    (h.free_arena)(arena);
                    arena = ptr::null_mut();
                }
                (h.restart_ui)(string(address));
                ui_flush();
                reovim_xfree(address.cast(), alloc);
                set_vim_var_string(id(h, 6), reason, -1);
                let mut quit_copy = ptr::null_mut();
                if (*ui.modifiers.cast::<NativeModifiers>()).flags & id(h, 5) != 0 {
                    let len = string_len(quit);
                    quit_copy = crate::allocation::reovim_xmalloc(len + 9, alloc).cast::<u8>();
                    ptr::copy_nonoverlapping(b"confirm ".as_ptr(), quit_copy, 8);
                    ptr::copy_nonoverlapping(quit, quit_copy.add(8), len + 1);
                    quit = quit_copy;
                }
                (h.command)(string(quit), &mut err);
                if err.kind != -1 {
                    restart_error(5, err.message);
                    api_clear_error((&mut err as *mut ApiError).cast());
                } else if !*ui.exiting {
                    restart_error(0, quit);
                }
                reovim_xfree(quit_copy.cast(), alloc);
            }
            set_vim_var_string(id(h, 6), ptr::null(), -1);
            if err.kind != -1 {
                restart_error(5, err.message);
                api_clear_error((&mut err as *mut ApiError).cast());
            }
            (h.free_arena)(arena);
            arena = ptr::null_mut();
            if !h.windows {
                let mut args = [object(c"chanclose(v:stderr)".as_ptr().cast(), h)];
                (h.rpc)(
                    channel_id(channel, h),
                    c"nvim_eval".as_ptr().cast(),
                    array(&mut args),
                    &mut arena,
                    &mut err,
                );
                api_clear_error((&mut err as *mut ApiError).cast());
                (h.free_arena)(arena);
            }
            let process = channel.cast::<u8>().add(*h.offsets.add(1)).cast();
            (h.stop)(process);
            if (h.wait)(process, -1, ptr::null_mut()) < 0 {
                restart_error(3, ptr::null());
            }
        }
        if stopped && (h.server_start)(listen) != 0 {
            restart_error(4, listen);
        }
        if h.windows {
            reovim_xfree(listen_alloc.cast(), alloc);
        }
    }
}

crate::foundations::layout!(
    reovim_command_restart_host_layout,
    RestartHost {
        ui,
        offsets,
        ids,
        windows,
        session,
        canonical,
        free_object,
        executable,
        argv,
        string,
        server_stop,
        server_start,
        environment,
        add_environment,
        start_job,
        rpc,
        free_arena,
        restart_ui,
        command,
        stop,
        wait
    }
);
