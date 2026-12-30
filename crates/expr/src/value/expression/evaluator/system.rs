//! Shell argument construction and byte serialization preserve Vim value contracts.
use super::retired::hosts;
use super::*;
use crate::event::channel::{ChannelFacts, ChannelKind, JobRequest};
use crate::os_shell;
use crate::value::expression::safe_tv;
use crate::value::shared::{OwnedDict, OwnedList};
use crate::value::{ValueMut, ValueRef};
use core::ffi::CStr;
use reovim_base::c_memory::text as duplicate_bytes;
use reovim_features::safe_facade::{DictRef, TypvalRef};
use reovim_state::typed_refs::{LiveBuffer, buf, win};
use std::ffi::CString;

pub type SystemHost = u8;
/// `PROF_YES`
const PROFILE_YES: i32 = 1;
/// `USE_CRNL` (defined only on MS-Windows)
const CRNL: bool = cfg!(windows);
enum SystemDiag<'a> {
    ExpectedStringOrList,
    EmptyList,
    NotExecutable(&'a CStr),
    NotAJob,
    InvalidJob,
}

fn emit_system_diag(diag: SystemDiag<'_>) {
    match diag {
        SystemDiag::ExpectedStringOrList => {
            safe_tv::emit_string_error(c"E475: Invalid argument: %s", c"expected String or List");
        }
        SystemDiag::EmptyList => {
            safe_tv::emit_error(c"E474: Invalid argument");
        }
        SystemDiag::NotExecutable(cmd) => {
            safe_tv::emit_string_error(
                c"E475: Invalid value for argument cmd: '%s' is not executable",
                cmd,
            );
        }
        SystemDiag::NotAJob => {
            safe_tv::emit_error(c"E900: Invalid channel id: not a job");
        }
        SystemDiag::InvalidJob => {
            safe_tv::emit_error(c"E900: Invalid channel id");
        }
    }
}

fn find_buf_live<'a>(buf_nr: i32) -> Option<LiveBuffer<'a>> {
    let lookup = if buf_nr == 0 {
        crate::value::window::host::curwin_live().map_or(0, |w| w.read(win::ALT_FNUM))
    } else {
        buf_nr
    };
    (lookup > 0)
        .then(|| crate::value::window::host::buffers_live_iter().find(|b| b.number() == lookup))
        .flatten()
}

/// Pure Safe Rust line serializer for `save_tv_as_string`: maps embedded `\n` to NUL
/// and optionally appends `\r\n` or `\n`.
fn append_serialized_line(out: &mut Vec<u8>, bytes: &[u8], append_nl: bool, crlf: bool) {
    out.extend(bytes.iter().map(|&b| if b == b'\n' { 0 } else { b }));
    if append_nl {
        if crlf {
            out.push(b'\r');
        }
        out.push(b'\n');
    }
}

/// Pure Safe Rust in-place `\r\n` -> `\n` normalization up to the first NUL byte.
#[cfg_attr(not(windows), allow(dead_code))]
fn strip_crnl_in_place(buf: &mut [u8]) -> usize {
    let mut read = 0usize;
    let mut write = 0usize;
    while read < buf.len() && buf[read] != 0 {
        if buf[read] == b'\r' && buf.get(read + 1) == Some(&b'\n') {
            read += 1;
        }
        buf[write] = buf[read];
        write += 1;
        read += 1;
    }
    if write < buf.len() {
        buf[write] = 0;
    }
    write
}

/// What a value gives to the input of a command.
pub(crate) enum SystemInput {
    /// After the error message.
    Invalid,
    /// No input, which is not the same as an empty text.
    None,
    Text(Vec<u8>),
}

pub(crate) fn reovim_system_save_string(tv: &Value, endnl: bool, crlf: bool) -> SystemInput {
    if tv.kind() == UNKNOWN {
        return SystemInput::None;
    }
    let mut buf = [0u8; 65];
    if !matches!(tv.kind(), LIST | NUMBER) {
        let Some(bytes) = ValueRef::from_value(tv).str_bytes(&mut buf) else {
            return SystemInput::Invalid;
        };
        return SystemInput::Text(bytes.to_vec());
    }
    if tv.kind() == NUMBER {
        let Some(buf_nr) = TypvalRef::from_ref(tv).as_number() else {
            return SystemInput::None;
        };
        let Some(live_buf) = find_buf_live(buf_nr as i32) else {
            hosts::reovim_system_missing_buffer(buf_nr);
            return SystemInput::Invalid;
        };
        let total_lines = live_buf.read(buf::LINES);
        if total_lines <= 0 {
            return SystemInput::None;
        }
        let mut out = Vec::new();
        for line in 1..=total_lines {
            crate::storage::memline::with_buf_line(live_buf, line, |bytes| {
                append_serialized_line(&mut out, bytes, true, false);
            });
        }
        if out.is_empty() {
            return SystemInput::None;
        }
        return SystemInput::Text(out);
    }
    let Some(lref) = safe_tv::list_ref(tv).map(|list| ListRef::from_ref(list)) else {
        return SystemInput::None;
    };
    if lref.is_empty() {
        return SystemInput::None;
    }
    // nvim asks for the length of all texts first, and gives the messages for those that are none twice.
    for item in lref.iter().map(|item| item.as_raw()) {
        if !matches!(item.kind(), STRING | NUMBER) {
            let _ = ValueRef::from_value(item).str_bytes(&mut buf);
        }
    }
    let mut out = Vec::new();
    let last_idx = (lref.len() as usize).saturating_sub(1);
    for (idx, item_tv) in lref.iter().enumerate() {
        let bytes = ValueRef::from_value(item_tv.as_raw())
            .str_bytes(&mut buf)
            .unwrap_or(b"");
        append_serialized_line(&mut out, bytes, endnl || idx < last_idx, crlf);
    }
    SystemInput::Text(out)
}

pub(crate) fn reovim_system_argv(
    tv: &Value,
    command: Option<&mut CString>,
    executable: Option<&mut bool>,
) -> Option<Vec<CString>> {
    let mut buf = [0u8; 65];
    if tv.kind() == STRING {
        let text = safe_tv::get_string_buf(tv, &mut buf).unwrap_or(c"");
        if let Some(cmd_out) = command {
            *cmd_out = text.to_owned();
        }
        let words = crate::os_shell::argv::shell_argv(Some(text), None);
        return Some(words.iter().map(|word| os_shell::word(word)).collect());
    }
    if tv.kind() != LIST {
        emit_system_diag(SystemDiag::ExpectedStringOrList);
        return None;
    }
    let Some(lref) = safe_tv::list_ref(tv)
        .map(|list| ListRef::from_ref(list))
        .filter(|l| !l.is_empty())
    else {
        emit_system_diag(SystemDiag::EmptyList);
        return None;
    };
    let first_cstr = lref
        .iter()
        .next()
        .and_then(|v| safe_tv::get_string_buf(v.as_raw(), &mut buf))?;
    let Some(program) = crate::filesystem::executable::executable_path(first_cstr) else {
        if let Some(exe_out) = executable {
            emit_system_diag(SystemDiag::NotExecutable(first_cstr));
            *exe_out = false;
        }
        return None;
    };
    if let Some(cmd_out) = command {
        *cmd_out = program.to_owned();
    }
    let mut argv = vec![program.to_owned()];
    for item in lref.iter().skip(1) {
        let bytes = ValueRef::from_value(item.as_raw()).str_bytes(&mut buf)?;
        argv.push(os_shell::word(bytes));
    }
    Some(argv)
}

pub fn reovim_system_output(args: &mut [Value], ret: &mut Value, retlist: bool) {
    let profiling = reovim_base::editor_globals::do_profiling() == PROFILE_YES;
    ValueMut::from_value(ret).set_empty_string();
    if safe_tv::is_secure() {
        return;
    }
    let input = match args
        .get(1)
        .map(|given| reovim_system_save_string(given, false, false))
    {
        Some(SystemInput::Invalid) => return,
        Some(SystemInput::Text(text)) => text,
        Some(SystemInput::None) | None => Vec::new(),
    };
    let mut executable = true;
    let argv = reovim_system_argv(&args[0], None, Some(&mut executable));
    let Some(argv) = argv else {
        if !executable {
            hosts::reovim_system_shell_error(-1);
        }
        return;
    };
    if reovim_base::option_values::VERBOSE.get() > 3 {
        hosts::reovim_system_verbose_message(&crate::os_shell::argv::shell_argv_to_str(&argv));
    }
    let wait = profiling.then(|| crate::profile_retired::prof_child_enter());
    let (status, mut output) = hosts::os_system(argv, input);
    if let Some(wait) = wait {
        crate::profile_retired::prof_child_exit(wait);
    }
    hosts::reovim_system_shell_error(i64::from(status));
    if !output.is_empty() {
        if retlist {
            let keep = args.get(2).map_or(0, |a| safe_tv::number_or_zero(a) as i32);
            *ret = crate::value::expression::bytes_to_lines(&output, keep != 0).into();
        } else {
            crate::text::replace_byte(&mut output, 0, 1);
            if CRNL {
                let len = strip_crnl_in_place(&mut output);
                output.truncate(len);
            }
            ValueMut::from_value(ret).set_bytes(&output);
        }
        return;
    }
    if retlist {
        ValueMut::from_value(ret).alloc_list(0);
    } else {
        ValueMut::from_value(ret).set_bytes(b"");
    }
}

/// Reads the callbacks of a job into `request`. False after the error message.
pub(crate) fn reovim_system_job_callbacks(options: &OwnedDict, request: &mut JobRequest) -> bool {
    for (key, slot) in [
        (&b"on_stdout"[..], &mut request.out.callback),
        (b"on_stderr", &mut request.err.callback),
        (b"on_exit", &mut request.on_exit),
    ] {
        let Some(callback) = options.callback(key) else {
            return false;
        };
        *slot = callback.into();
    }
    for (key, reader) in [
        (&b"stdout_buffered"[..], &mut request.out),
        (b"stderr_buffered", &mut request.err),
    ] {
        reader.buffered = DictRef::from_ref(options).get_number_def(key, 0) != 0;
        if reader.buffered && reader.callback.is_none() {
            reader.dict = Some(options.clone());
        }
    }
    true
}

/// The channel of the job `id` while the process runs. `show` gives an error message without one.
pub fn reovim_system_find_job(id: u64, show: bool) -> Option<ChannelFacts> {
    let channel = crate::event::channel::facts(id);
    let not_a_job = channel.is_some_and(|channel| channel.kind != ChannelKind::Job);
    let running = channel
        .filter(|channel| !not_a_job && reovim_state::event::proc::is_running(channel.process));
    if show && running.is_none() {
        emit_system_diag(if not_a_job {
            SystemDiag::NotAJob
        } else {
            SystemDiag::InvalidJob
        });
    }
    running
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_serialized_line_maps_embedded_newlines_and_terminators() {
        let mut out = Vec::new();
        append_serialized_line(&mut out, b"a\nb", true, false);
        append_serialized_line(&mut out, b"c", false, false);
        assert_eq!(out, b"a\0b\nc");

        let mut crlf = Vec::new();
        append_serialized_line(&mut crlf, b"line1", true, true);
        assert_eq!(crlf, b"line1\r\n");
    }

    #[test]
    fn strip_crnl_in_place_collapses_crlf_and_preserves_lone_cr() {
        let mut buf = b"a\r\nb\rc\r\n\0".to_vec();
        let len = strip_crnl_in_place(&mut buf);
        assert_eq!(&buf[..=len], b"a\nb\rc\n\0");
    }
}
