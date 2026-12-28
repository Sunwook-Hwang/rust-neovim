//! Job creation and terminal lifecycle preserve callback and autocommand ordering.
#[allow(unused_imports)]
use self::job_start_funcs_retired::*;
use super::*;
use crate::decoration::ApiError;
use crate::event::channel::{self, ChannelHold, JobRequest};
use reovim_base::terminal_id::TerminalId;
use reovim_features::safe_facade::DictRef as FacadeDictRef;
use reovim_state::typed_refs::buf;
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
fn option(dict: Option<&OwnedDict>, key: &[u8]) -> i64 {
    dict.map_or(0, |d| FacadeDictRef::from_ref(d).get_number_def(key, 0))
}
/// The text of an option: "" for a value that has none, after the error message.
fn option_text(dict: &Dict, key: &[u8]) -> Option<CString> {
    dict.with_text(key, CStr::to_owned)
}
/// The terminal of the channel, when its buffer is there.
fn live_terminal(channel: &ChannelHold) -> Option<TerminalId> {
    let term = channel.facts()?.term;
    term.filter(|&term| funcs_retired::native::terminal_buf(term) != 0)
}
/// Reads the options of a job into `request`, and gives `term` and `clear_env`. `None` after the error
/// message.
fn read_options(options: &mut Dict, request: &mut JobRequest) -> Option<(bool, bool)> {
    use job_start_funcs_retired::reovim_job_diagnostic as diagnostic;
    let flag = |key: &[u8]| FacadeDictRef::from_ref(options).get_number_def(key, 0) != 0;
    request.detach = flag(b"detach");
    request.rpc = flag(b"rpc");
    let term = flag(b"term");
    request.pty = term || flag(b"pty");
    let clear = flag(b"clear_env");
    request.overlapped = flag(b"overlapped");
    if let Some(input) = option_text(options, b"stdin") {
        match input.to_bytes() {
            b"null" => request.no_input = true,
            b"pipe" => {}
            _ => diagnostic(1, Some(&input), 0),
        }
    }
    let invalid = if options.find_value(b"term").is_some_and(|v| v.kind != BOOL) {
        Some(c"'term' must be Boolean")
    } else if request.pty && request.rpc {
        Some(c"job cannot have both 'pty' and 'rpc' options set")
    } else if MICROSOFT && request.pty && request.overlapped {
        Some(c"job cannot have both 'pty' and 'overlapped' options set")
    } else {
        None
    };
    if let Some(message) = invalid {
        diagnostic(0, Some(message), 0);
        return None;
    }
    request.cwd = option_text(options, b"cwd").filter(|cwd| !cwd.is_empty());
    if let Some(cwd) = &request.cwd
        && !funcs_retired::native::os_isdir(cwd)
    {
        diagnostic(0, Some(c"expected valid directory"), 0);
        return None;
    }
    if options.find_value(b"env").is_some_and(|v| v.kind != DICT) {
        diagnostic(0, Some(c"env"), 0);
        return None;
    }
    system::reovim_system_job_callbacks(options, request).then_some((term, clear))
}
/// Makes the current buffer ready for a terminal and takes the size of the window. False after the
/// error message.
fn prepare_terminal(request: &mut JobRequest) -> bool {
    if funcs_retired::native::text_locked() {
        funcs_retired::native::text_locked_msg();
        return false;
    }
    let Some(cur_buf) = crate::value::window::host::curbuf_live() else {
        return false;
    };
    if cur_buf.changed() != 0 {
        job_start_funcs_retired::reovim_job_diagnostic(2, None, 0);
        return false;
    }
    if let Some(current_terminal) = cur_buf.read(buf::TERMINAL) {
        if funcs_retired::native::terminal_running(current_terminal) {
            job_start_funcs_retired::reovim_job_diagnostic(3, None, cur_buf.number());
            return false;
        }
        funcs_retired::native::buf_close_terminal(
            reovim_base::buffer_store::BufferNumber::of(cur_buf).get_mut(),
        );
    }
    debug_assert!(!request.rpc);
    request.cwd.get_or_insert_with(|| c".".to_owned());
    request.overlapped = false;
    request.detach = false;
    request.no_input = false;
    if let Some(cur_win) = crate::value::window::host::curwin_live() {
        if request.width == 0 {
            request.width = cur_win
                .view_width()
                .wrapping_sub(funcs_retired::native::win_col_off(cur_win))
                .max(0) as u16;
        }
        if request.height == 0 {
            request.height = cur_win.view_height() as u16;
        }
    }
    true
}

pub fn reovim_job_start(args: &mut [Value], result: &mut Value) {
    ValueMut::from_value(result).set_number(0);
    if safe_tv::is_secure() {
        return;
    }
    let mut command = CString::default();
    let mut executable = true;
    let argv = system::reovim_system_argv(&args[0], Some(&mut command), Some(&mut executable));
    let Some(argv) = argv else {
        ValueMut::from_value(result).set_number(if executable { 0 } else { -1 });
        return;
    };
    if args.get(1).is_some_and(|v| v.kind != DICT) {
        job_start_funcs_retired::reovim_job_diagnostic(0, Some(c"expected dictionary"), 0);
        return;
    }
    let mut request = JobRequest {
        argv,
        ..JobRequest::default()
    };
    // User code can change the arguments before the last use of the options.
    let mut options = args.get(1).and_then(Value::share_dict);
    let (mut term, mut clear) = (false, false);
    if let Some(options) = options.as_deref_mut() {
        let Some(flags) = read_options(options, &mut request) else {
            return;
        };
        (term, clear) = flags;
    }
    let options = options.as_ref();
    request.width = option(options, b"width") as u16;
    request.height = option(options, b"height") as u16;
    if term && !prepare_terminal(&mut request) {
        return;
    }
    let term_name = if term {
        Some(c"xterm-256color".to_owned())
    } else if request.pty {
        let given = options.and_then(|options| option_text(options, b"TERM"));
        Some(given.unwrap_or_else(|| c"ansi".to_owned()))
    } else {
        None
    };
    request.env = Some(job_environment::reovim_job_environment(
        options.and_then(|options| options.find_value(b"env")),
        clear,
        request.pty,
        true,
        term_name.as_deref(),
    ));
    let cwd = request.cwd.clone();
    let id = match funcs_retired::native::reovim_channel_job_start_native(request) {
        Ok(id) => id,
        Err(status) => {
            result.set_number(status);
            return;
        }
    };
    result.set_number(id as i64);
    if !term {
        funcs_retired::native::reovim_channel_create_event_native(id);
        return;
    }
    let Some(process) = channel::facts(id).map(|channel| channel.process) else {
        return;
    };
    let pid = reovim_state::event::proc::pid(process);
    let Some(mut buf_mut) = crate::value::window::host::curbuf_live_mut() else {
        return;
    };
    buf_mut.write(buf::SWAPFILE, 0);
    if !buf_mut.as_ref().is_loaded() {
        // SAFETY: the current buffer is live.
        let opened = unsafe { funcs_retired::native::ml_open(buf_mut.as_ptr()) };
        if opened == 0 {
            reovim_state::event::proc::stop(process);
            channel::give_up(id);
            return;
        }
    }
    let Some(channel) = ChannelHold::new(id) else {
        return;
    };
    funcs_retired::native::reovim_channel_terminal_alloc_native(buf_mut.as_ref().to_mut(), id);
    crate::autocmd::fire(crate::autocmd::AutoEvent::new(
        EVENTS[0],
        reovim_base::buffer_store::BufferNumber::of(buf_mut.as_ref()),
    ));
    'terminal: {
        if live_terminal(&channel).is_none() {
            break 'terminal;
        }
        let full = crate::paths::native::full_name_text(cwd.as_deref().unwrap_or(c"."), false);
        let shown_cwd =
            crate::environment::home::shown_buffer_name(None, Some(&full), HOST_IO_SIZE);
        let mut name = vec![0; HOST_NAME_SIZE];
        format_terminal_bufname(&mut name, &shown_cwd, pid, command.to_bytes());
        funcs_retired::native::setfname(
            reovim_base::buffer_store::BufferNumber::of(buf_mut.as_ref()).get_mut(),
            CStr::from_bytes_until_nul(&name).ok(),
            None,
            true,
        );
        crate::autocmd::fire(crate::autocmd::AutoEvent::new(
            EVENTS[1],
            reovim_base::buffer_store::BufferNumber::of(buf_mut.as_ref()),
        ));
        if live_terminal(&channel).is_none() {
            break 'terminal;
        }
        let prev_locked = buf_mut.read(buf::LOCKED);
        buf_mut.write(buf::LOCKED, prev_locked.wrapping_add(1));
        // It stays while the watchers of the two variables run.
        let variables = crate::value::window::scope_vars::of_buffer(buf_mut.as_ref());
        let vars_dict = variables
            .as_ref()
            .map_or(ptr::null_mut(), OwnedDict::as_ptr);
        for (name, value) in [
            (c"terminal_job_id", id as i64),
            (c"terminal_job_pid", i64::from(pid)),
        ] {
            let mut error = ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            // SAFETY: `variables` holds the dictionary, and the name is a constant.
            unsafe {
                funcs_retired::native::reovim_api_indirect_reovim_job_set_variable(
                    crate::value::DictHandle::new(vars_dict),
                    name.as_ptr().cast(),
                    value,
                    &mut error,
                );
            }
            funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
        }
        let cur_locked = buf_mut.read(buf::LOCKED);
        buf_mut.write(buf::LOCKED, cur_locked.wrapping_sub(1));
        if let Some(term) = live_terminal(&channel) {
            funcs_retired::native::terminal_open(term);
        }
    }
    funcs_retired::native::reovim_channel_create_event_native(id);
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
