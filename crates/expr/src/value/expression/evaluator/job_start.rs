//! Job creation and terminal lifecycle preserve callback and autocommand ordering.
#[allow(unused_imports)]
use self::job_start_funcs_retired::*;
use super::*;
use crate::decoration::ApiError;
use reovim_base::terminal_id::TerminalId;
use reovim_features::safe_facade::{DictRef as FacadeDictRef, TypvalKind};
use reovim_state::typed_refs::buf;
const CHANNEL_ID_OFFSET: usize = reovim_state::event::channel_facade::ID;
const CHANNEL_PROC_OFFSET: usize = reovim_state::event::channel_facade::PROCESS;
const CHANNEL_TERM_OFFSET: usize = reovim_state::event::channel_facade::TERM;
const MICROSOFT: bool = cfg!(windows);
const EVENTS: [i32; 2] = [5, 4];
const HOST_NAME_SIZE: usize = NAME_SIZE;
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
fn option(dict: Option<&Dict>, key: &[u8]) -> i64 {
    dict.map_or(0, |d| FacadeDictRef::from_ref(d).get_number_def(key, 0))
}
/// The terminal of the channel, when its buffer is there.
unsafe fn live_terminal(channel: *mut u8) -> Option<TerminalId> {
    // SAFETY: `channel` is a live `Channel*` on the editor main thread.
    let term = unsafe {
        *channel
            .add(CHANNEL_TERM_OFFSET)
            .cast::<Option<TerminalId>>()
    };
    term.filter(|&term| funcs_retired::native::terminal_buf(term) != 0)
}

pub fn reovim_job_start(args: &mut [Value], result: &mut Value) {
    ValueMut::from_value(result).set_number(0);
    if safe_tv::is_secure() {
        return;
    }
    // SAFETY: `args` and `result` are valid references on the editor main thread.
    unsafe {
        // The channel takes `argv`, and frees it with the process.
        let mut command = CString::default();
        let mut executable = true;
        let argv = system::reovim_system_argv(&args[0], Some(&mut command), Some(&mut executable));
        if argv.is_null() {
            ValueMut::from_value(result).set_number(if executable { 0 } else { -1 });
            return;
        }
        if args.get(1).is_some_and(|v| v.kind != DICT) {
            job_start_funcs_retired::reovim_job_diagnostic(0, Some(c"expected dictionary"), 0);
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
        let mut stdout = empty_callback_reader();
        let mut stderr = empty_callback_reader();
        let mut exit = Callback::None;
        let mut cwd: *const u8 = ptr::null();
        // An autocommand can change the options before the last use of the directory.
        let own_cwd;
        let mut environment = None;
        if let Some(arg1) = args.get(1)
            && let Some(dict_ptr) = TypvalRef::from_ref(arg1).as_dict_ptr()
        {
            options = dict_ptr;
            let opts_ref = FacadeDictRef::from_ref(&*dict_ptr);
            detach = opts_ref.get_number_def(b"detach", 0) != 0;
            rpc = opts_ref.get_number_def(b"rpc", 0) != 0;
            term = opts_ref.get_number_def(b"term", 0) != 0;
            pty = term || opts_ref.get_number_def(b"pty", 0) != 0;
            clear = opts_ref.get_number_def(b"clear_env", 0) != 0;
            overlapped = opts_ref.get_number_def(b"overlapped", 0) != 0;
            let input = opts_ref.text_ptr(b"stdin");
            if !input.is_null() {
                let input_cstr = core::ffi::CStr::from_ptr(input.cast());
                let text = input_cstr.to_bytes();
                if text == b"null" {
                    stdin = 1;
                } else if text != b"pipe" {
                    job_start_funcs_retired::reovim_job_diagnostic(1, Some(input_cstr), 0);
                }
            }
            let invalid = if opts_ref
                .find("term")
                .is_some_and(|v| v.kind() != TypvalKind::Bool)
            {
                Some(c"'term' must be Boolean")
            } else if pty && rpc {
                Some(c"job cannot have both 'pty' and 'rpc' options set")
            } else if MICROSOFT && pty && overlapped {
                Some(c"job cannot have both 'pty' and 'overlapped' options set")
            } else {
                None
            };
            if let Some(message) = invalid {
                job_start_funcs_retired::reovim_job_diagnostic(0, Some(message), 0);
                funcs_retired::native::shell_free_argv(argv);
                return;
            }
            let directory = opts_ref.text_ptr(b"cwd");
            if !directory.is_null() && *directory != 0 {
                own_cwd = core::ffi::CStr::from_ptr(directory.cast()).to_owned();
                cwd = own_cwd.as_ptr().cast();
                if !funcs_retired::native::os_isdir(core::ffi::CStr::from_ptr(cwd.cast())) {
                    job_start_funcs_retired::reovim_job_diagnostic(
                        0,
                        Some(c"expected valid directory"),
                        0,
                    );
                    funcs_retired::native::shell_free_argv(argv);
                    return;
                }
            }
            environment = opts_ref.find("env");
            if environment.is_some_and(|v| v.kind() != TypvalKind::Dict) {
                job_start_funcs_retired::reovim_job_diagnostic(0, Some(c"env"), 0);
                funcs_retired::native::shell_free_argv(argv);
                return;
            }
            if !system::reovim_system_job_callbacks(
                &mut *options,
                &mut stdout,
                &mut stderr,
                &mut exit,
            ) {
                funcs_retired::native::shell_free_argv(argv);
                return;
            }
        }
        let mut width = option(options.as_ref(), b"width") as u16;
        let mut height = option(options.as_ref(), b"height") as u16;
        let mut term_name: *const u8 = ptr::null();
        if term {
            if funcs_retired::native::text_locked() {
                funcs_retired::native::text_locked_msg();
                funcs_retired::native::shell_free_argv(argv);
                return;
            }
            let Some(cur_buf) = crate::value::window::host::curbuf_live() else {
                funcs_retired::native::shell_free_argv(argv);
                return;
            };
            if cur_buf.changed() != 0 {
                job_start_funcs_retired::reovim_job_diagnostic(2, None, 0);
                funcs_retired::native::shell_free_argv(argv);
                return;
            }
            if let Some(current_terminal) = cur_buf.read(buf::TERMINAL) {
                if funcs_retired::native::terminal_running(current_terminal) {
                    job_start_funcs_retired::reovim_job_diagnostic(3, None, cur_buf.number());
                    funcs_retired::native::shell_free_argv(argv);
                    return;
                }
                funcs_retired::native::buf_close_terminal(
                    reovim_base::buffer_store::BufferNumber::of(cur_buf).get_mut(),
                );
            }
            debug_assert!(!rpc);
            term_name = c"xterm-256color".as_ptr().cast();
            if cwd.is_null() {
                cwd = c".".as_ptr().cast();
            }
            overlapped = false;
            detach = false;
            stdin = 0;
            if let Some(cur_win) = crate::value::window::host::curwin_live() {
                if width == 0 {
                    width = cur_win
                        .view_width()
                        .wrapping_sub(funcs_retired::native::win_col_off(cur_win))
                        .max(0) as u16;
                }
                if height == 0 {
                    height = cur_win.view_height() as u16;
                }
            }
        }
        if pty {
            if term_name.is_null() {
                term_name = options
                    .as_ref()
                    .map_or(ptr::null_mut(), |options| options.text_ptr(b"TERM"));
            }
            if term_name.is_null() {
                term_name = c"ansi".as_ptr().cast();
            }
        }
        let env = job_environment::reovim_job_environment(
            environment.map(|given| given.as_raw()),
            clear,
            pty,
            true,
            term_name,
        );
        let mut status = result.as_number().unwrap_or(0);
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
            crate::value::DictHandle::new(env.into_raw()),
            &mut status,
        );
        result.set_number(status);
        if channel.is_null() {
            return;
        }
        if !term {
            funcs_retired::native::reovim_channel_create_event_native(channel, ptr::null());
            return;
        }
        if status <= 0 {
            return;
        }
        let process = *channel
            .add(CHANNEL_PROC_OFFSET)
            .cast::<Option<reovim_state::event::proc::ProcId>>();
        let pid = reovim_state::event::proc::pid(process);
        let Some(mut buf_mut) = crate::value::window::host::curbuf_live_mut() else {
            return;
        };
        buf_mut.write(buf::SWAPFILE, 0);
        if !buf_mut.as_ref().is_loaded() && funcs_retired::native::ml_open(buf_mut.as_ptr()) == 0 {
            reovim_state::event::proc::stop(process);
            funcs_retired::native::reovim_channel_decref_native(channel);
            return;
        }
        funcs_retired::native::reovim_channel_incref_native(channel);
        funcs_retired::native::reovim_channel_terminal_alloc_native(
            buf_mut.as_ref().to_mut(),
            *channel.add(CHANNEL_ID_OFFSET).cast::<u64>(),
        );
        crate::autocmd::fire(crate::autocmd::AutoEvent::new(
            EVENTS[0],
            reovim_base::buffer_store::BufferNumber::of(buf_mut.as_ref()),
        ));
        'terminal: {
            if live_terminal(channel.cast()).is_none() {
                break 'terminal;
            }
            let mut name = vec![0; HOST_NAME_SIZE];
            funcs_retired::native::vim_FullName(cwd, name.as_mut_ptr(), HOST_NAME_SIZE, false);
            let shown_cwd = crate::environment::home::shown_buffer_name(
                None,
                core::ffi::CStr::from_bytes_until_nul(&name).ok(),
                HOST_IO_SIZE,
            );
            format_terminal_bufname(&mut name, &shown_cwd, pid, command.to_bytes());
            funcs_retired::native::setfname(
                reovim_base::buffer_store::BufferNumber::of(buf_mut.as_ref()).get_mut(),
                core::ffi::CStr::from_bytes_until_nul(&name).ok(),
                None,
                true,
            );
            crate::autocmd::fire(crate::autocmd::AutoEvent::new(
                EVENTS[1],
                reovim_base::buffer_store::BufferNumber::of(buf_mut.as_ref()),
            ));
            if live_terminal(channel.cast()).is_none() {
                break 'terminal;
            }
            let mut error = ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            let prev_locked = buf_mut.read(buf::LOCKED);
            buf_mut.write(buf::LOCKED, prev_locked.wrapping_add(1));
            // It stays while the watchers of the two variables run.
            let variables = crate::value::window::scope_vars::of_buffer(buf_mut.as_ref());
            let vars_dict = variables
                .as_ref()
                .map_or(ptr::null_mut(), OwnedDict::as_ptr);
            funcs_retired::native::reovim_api_indirect_reovim_job_set_variable(
                crate::value::DictHandle::new(vars_dict),
                c"terminal_job_id".as_ptr().cast(),
                *channel.add(CHANNEL_ID_OFFSET).cast::<u64>() as i64,
                &mut error,
            );
            funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
            funcs_retired::native::reovim_api_indirect_reovim_job_set_variable(
                crate::value::DictHandle::new(vars_dict),
                c"terminal_job_pid".as_ptr().cast(),
                i64::from(pid),
                &mut error,
            );
            funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
            let cur_locked = buf_mut.read(buf::LOCKED);
            buf_mut.write(buf::LOCKED, cur_locked.wrapping_sub(1));
            if let Some(term) = live_terminal(channel.cast()) {
                funcs_retired::native::terminal_open(term);
            }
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
