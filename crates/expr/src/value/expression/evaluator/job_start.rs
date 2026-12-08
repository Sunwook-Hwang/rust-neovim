//! Job creation and terminal lifecycle preserve callback and autocommand ordering.
#[allow(unused_imports)]
use self::job_start_funcs_retired::*;
use super::*;
use crate::decoration::ApiError;
const SYSTEM: *const system::SystemHost = &raw const reovim_system_host;
const BUFFER: *const *mut u8 = curbuf.get().cast_const().cast();
const WINDOW: *const *mut u8 = curwin.get().cast_const().cast();
const OFFSETS: [usize; 13] = [
    208, 12480, 0, 10672, 16, 144, 11160, 504, 500, 56, 32, 1848, 0,
];
const MICROSOFT: bool = cfg!(windows);
const EVENTS: [i32; 2] = [5, 4];
const NAME_BUFFER: *mut u8 = NameBuff.get().cast();
const HOST_NAME_SIZE: usize = NAME_SIZE;
const IO: *mut u8 = IObuff.get().cast();
const HOST_IO_SIZE: usize = IO_SIZE;

/// Pure Safe Rust formatter for terminal buffer names: `"term://<cwd>//<pid>:<cmd>\0"`,
/// stripping a trailing `/` or `\` when `cwd.len() > 1` and expanding `"/"` to `"/."`.
pub(crate) fn format_terminal_bufname(
    dst: &mut [u8],
    cwd: &[u8],
    pid: i32,
    command: &[u8],
) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    let mut push = |bytes: &[u8]| {
        let take = bytes.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&bytes[..take]);
        pos += take;
    };
    let norm_cwd: &[u8] = if cwd == b"/" {
        b"/."
    } else if cwd.len() > 1 && matches!(cwd.last(), Some(b'\\' | b'/')) {
        &cwd[..cwd.len() - 1]
    } else {
        cwd
    };
    let mut pid_buf = [0u8; 16];
    let mut start = pid_buf.len();
    let mut mag = i64::from(pid).unsigned_abs();
    loop {
        start -= 1;
        pid_buf[start] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if pid < 0 {
        start -= 1;
        pid_buf[start] = b'-';
    }
    push(b"term://");
    push(norm_cwd);
    push(b"//");
    push(&pid_buf[start..]);
    push(b":");
    push(command);
    dst[pos] = 0;
    pos
}
unsafe fn option(dict: *const Dict, key: *const u8) -> i64 {
    unsafe { crate::value::reovim_tv_dict_get_number_def(dict, key, 0) }
}
unsafe fn live_terminal(channel: *mut u8) -> bool {
    unsafe {
        let term = *channel.add(OFFSETS[11]).cast::<*mut u8>();
        !term.is_null() && funcs_retired::native::terminal_buf(term.cast()) != 0
    }
}
/// # Safety
/// Native channel services take argv/environment/callback ownership and can reenter buffer state.
pub unsafe extern "C" fn reovim_job_start(args: *mut Value, result: *mut Value) {
    unsafe {
        (*result).kind = NUMBER;
        (*result).data.number = 0;
        if crate::value::expression::evaluator::eval_host::secure() {
            return;
        }
        let mut command = ptr::null();
        let mut executable = true;
        let argv = system::reovim_system_argv(SYSTEM, args, &mut command, &mut executable);
        if argv.is_null() {
            (*result).data.number = if executable { 0 } else { -1 };
            return;
        }
        if (*args.add(1)).kind != DICT && (*args.add(1)).kind != UNKNOWN {
            job_start_funcs_retired::reovim_job_diagnostic(
                0,
                c"expected dictionary".as_ptr().cast(),
                0,
            );
            funcs_retired::native::shell_free_argv(argv);
            return;
        }
        let mut options = ptr::null_mut();
        let mut detach = false;
        let mut rpc = false;
        let mut pty = false;
        let mut term = false;
        let mut clear = false;
        let mut overlapped = false;
        let mut stdin = 0;
        let mut stdout = core::mem::MaybeUninit::<CallbackReader>::zeroed().assume_init();
        let mut stderr = core::mem::MaybeUninit::<CallbackReader>::zeroed().assume_init();
        let mut exit = Callback {
            data: CallbackPayload {
                pointer: ptr::null_mut(),
            },
            kind: 0,
        };
        let mut cwd: *const u8 = ptr::null();
        let mut environment = ptr::null_mut();
        if (*args.add(1)).kind == DICT {
            options = (*args.add(1)).data.dict;
            detach = option(options, c"detach".as_ptr().cast()) != 0;
            rpc = option(options, c"rpc".as_ptr().cast()) != 0;
            term = option(options, c"term".as_ptr().cast()) != 0;
            pty = term || option(options, c"pty".as_ptr().cast()) != 0;
            clear = option(options, c"clear_env".as_ptr().cast()) != 0;
            overlapped = option(options, c"overlapped".as_ptr().cast()) != 0;
            let input =
                funcs_retired::native::tv_dict_get_string(options, c"stdin".as_ptr().cast(), false);
            if !input.is_null() {
                let text = std::ffi::CStr::from_ptr(input.cast()).to_bytes();
                if text == b"null" {
                    stdin = 1;
                } else if text != b"pipe" {
                    job_start_funcs_retired::reovim_job_diagnostic(1, input, 0);
                }
            }
            let terminal = crate::value::reovim_tv_dict_find(options, c"term".as_ptr().cast(), 4);
            let invalid = if !terminal.is_null() && (*terminal).value.kind != BOOL {
                Some(c"'term' must be Boolean")
            } else if pty && rpc {
                Some(c"job cannot have both 'pty' and 'rpc' options set")
            } else if MICROSOFT && pty && overlapped {
                Some(c"job cannot have both 'pty' and 'overlapped' options set")
            } else {
                None
            };
            if let Some(message) = invalid {
                job_start_funcs_retired::reovim_job_diagnostic(0, message.as_ptr().cast(), 0);
                funcs_retired::native::shell_free_argv(argv);
                return;
            }
            let directory =
                funcs_retired::native::tv_dict_get_string(options, c"cwd".as_ptr().cast(), false);
            if !directory.is_null() && *directory != 0 {
                cwd = directory;
                if !funcs_retired::native::os_isdir(cwd) {
                    job_start_funcs_retired::reovim_job_diagnostic(
                        0,
                        c"expected valid directory".as_ptr().cast(),
                        0,
                    );
                    funcs_retired::native::shell_free_argv(argv);
                    return;
                }
            }
            environment = crate::value::reovim_tv_dict_find(options, c"env".as_ptr().cast(), 3);
            if !environment.is_null() && (*environment).value.kind != DICT {
                job_start_funcs_retired::reovim_job_diagnostic(0, c"env".as_ptr().cast(), 0);
                funcs_retired::native::shell_free_argv(argv);
                return;
            }
            if !system::reovim_system_job_callbacks(
                SYSTEM,
                options,
                &mut stdout,
                &mut stderr,
                &mut exit,
            ) {
                funcs_retired::native::shell_free_argv(argv);
                return;
            }
        }
        let mut width = option(options, c"width".as_ptr().cast()) as u16;
        let mut height = option(options, c"height".as_ptr().cast()) as u16;
        let mut term_name: *const u8 = ptr::null();
        if term {
            if funcs_retired::native::text_locked() {
                funcs_retired::native::text_locked_msg();
                funcs_retired::native::shell_free_argv(argv);
                return;
            }
            if *(*BUFFER).add(OFFSETS[0]).cast::<i32>() != 0 {
                job_start_funcs_retired::reovim_job_diagnostic(2, ptr::null(), 0);
                funcs_retired::native::shell_free_argv(argv);
                return;
            }
            let current_terminal = *(*BUFFER).add(OFFSETS[1]).cast::<*mut u8>();
            if !current_terminal.is_null() {
                if funcs_retired::native::terminal_running(current_terminal.cast()) {
                    job_start_funcs_retired::reovim_job_diagnostic(
                        3,
                        ptr::null(),
                        *(*BUFFER).add(OFFSETS[2]).cast::<i32>(),
                    );
                    funcs_retired::native::shell_free_argv(argv);
                    return;
                }
                funcs_retired::native::buf_close_terminal((*BUFFER).cast());
            }
            job_start_funcs_retired::reovim_job_assert(!rpc);
            term_name = c"xterm-256color".as_ptr().cast();
            if cwd.is_null() {
                cwd = c".".as_ptr().cast();
            }
            overlapped = false;
            detach = false;
            stdin = 0;
            if width == 0 {
                width = (*(*WINDOW).add(OFFSETS[7]).cast::<i32>())
                    .wrapping_sub(funcs_retired::native::win_col_off((*WINDOW).cast()))
                    .max(0) as u16;
            }
            if height == 0 {
                height = *(*WINDOW).add(OFFSETS[8]).cast::<i32>() as u16;
            }
        }
        if pty {
            if term_name.is_null() {
                term_name = funcs_retired::native::tv_dict_get_string(
                    options,
                    c"TERM".as_ptr().cast(),
                    false,
                );
            }
            if term_name.is_null() {
                term_name = c"ansi".as_ptr().cast();
            }
        }
        let env = job_environment::reovim_job_environment(environment, clear, pty, true, term_name);
        let channel = funcs_retired::native::reovim_channel_job_start_native(
            argv,
            ptr::null(),
            stdout,
            stderr,
            exit,
            pty,
            rpc,
            overlapped,
            detach,
            stdin,
            cwd,
            width,
            height,
            env,
            ptr::addr_of_mut!((*result).data.number),
        );
        if channel.is_null() {
            return;
        }
        if !term {
            funcs_retired::native::reovim_channel_create_event_native(channel, ptr::null());
            return;
        }
        if (*result).data.number <= 0 {
            return;
        }
        let pid = *channel.add(OFFSETS[9]).cast::<i32>();
        let buffer = *BUFFER;
        *buffer.add(OFFSETS[3]).cast::<i32>() = 0;
        if (*buffer.add(OFFSETS[4]).cast::<*mut u8>()).is_null()
            && funcs_retired::native::ml_open(buffer.cast()) == 0
        {
            funcs_retired::native::proc_stop(channel.add(OFFSETS[10]).cast());
            funcs_retired::native::reovim_channel_decref_native(channel);
            return;
        }
        funcs_retired::native::reovim_channel_incref_native(channel);
        funcs_retired::native::reovim_channel_terminal_alloc_native(buffer.cast(), channel);
        job_start_funcs_retired::reovim_job_autocmd(EVENTS[0], buffer);
        'terminal: {
            if !live_terminal(channel.cast()) {
                break 'terminal;
            }
            funcs_retired::native::vim_FullName(cwd, NAME_BUFFER, HOST_NAME_SIZE, false);
            let len = job_start_funcs_retired::reovim_job_home(NAME_BUFFER, IO, HOST_IO_SIZE);
            let cwd_slice = core::slice::from_raw_parts(IO, len.min(HOST_IO_SIZE));
            let cmd_slice = core::ffi::CStr::from_ptr(command.cast()).to_bytes();
            let name_slice = core::slice::from_raw_parts_mut(NAME_BUFFER, HOST_NAME_SIZE);
            format_terminal_bufname(name_slice, cwd_slice, pid, cmd_slice);
            funcs_retired::native::setfname(buffer.cast(), NAME_BUFFER, ptr::null_mut(), true);
            job_start_funcs_retired::reovim_job_autocmd(EVENTS[1], buffer);
            if !live_terminal(channel.cast()) {
                break 'terminal;
            }
            let mut error = ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            *buffer.add(OFFSETS[5]).cast::<i32>() =
                (*buffer.add(OFFSETS[5]).cast::<i32>()).wrapping_add(1);
            funcs_retired::native::reovim_api_indirect_reovim_job_set_variable(
                *buffer.add(OFFSETS[6]).cast::<*mut Dict>(),
                c"terminal_job_id".as_ptr().cast(),
                *channel.add(OFFSETS[12]).cast::<u64>() as i64,
                &mut error,
            );
            funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
            funcs_retired::native::reovim_api_indirect_reovim_job_set_variable(
                *buffer.add(OFFSETS[6]).cast::<*mut Dict>(),
                c"terminal_job_pid".as_ptr().cast(),
                i64::from(pid),
                &mut error,
            );
            funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
            *buffer.add(OFFSETS[5]).cast::<i32>() =
                (*buffer.add(OFFSETS[5]).cast::<i32>()).wrapping_sub(1);
            if !live_terminal(channel.cast()) {
                break 'terminal;
            }
            funcs_retired::native::terminal_open(channel.add(OFFSETS[11]).cast(), buffer.cast());
        }
        funcs_retired::native::reovim_channel_create_event_native(channel, ptr::null());
        funcs_retired::native::reovim_channel_decref_native(channel);
    }
}

#[path = "job_start_funcs_retired.rs"]
pub mod job_start_funcs_retired;

#[cfg(test)]
mod tests {
    use super::format_terminal_bufname;

    #[test]
    fn format_terminal_bufname_normalizes_root_and_trailing_slashes() {
        let mut buf = [0xffu8; 64];
        let n = format_terminal_bufname(&mut buf, b"/tmp/work/", 1234, b"/bin/sh");
        assert_eq!(&buf[..n + 1], b"term:///tmp/work//1234:/bin/sh\0");

        let n = format_terminal_bufname(&mut buf, b"/", 7, b"zsh");
        assert_eq!(&buf[..n + 1], b"term:///.//7:zsh\0");

        let n = format_terminal_bufname(&mut buf, b"~/proj", 42, b"bash");
        assert_eq!(&buf[..n + 1], b"term://~/proj//42:bash\0");
    }
}
