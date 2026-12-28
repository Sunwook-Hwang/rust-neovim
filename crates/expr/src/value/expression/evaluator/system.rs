//! Shell argument construction and byte serialization preserve Vim value contracts.
use super::retired::hosts;
use super::*;
use crate::value::expression::safe_tv;
use crate::value::owned::{OwnedDict, OwnedList};
use crate::value::{ValueMut, ValueRef, duplicate_bytes};
use core::ffi::CStr;
use reovim_features::safe_facade::{DictRef, TypvalRef};
use reovim_state::typed_refs::{LiveBuffer, buf, win};

pub type SystemHost = u8;
/// `PROF_YES`
const PROFILE_YES: i32 = 1;
/// `USE_CRNL` (defined only on MS-Windows)
const CRNL: bool = cfg!(windows);
/// `offsetof(Channel, streamtype)`
const CHANNEL_TYPE: usize = 24;
/// `offsetof(Channel, stream.proc)`
const CHANNEL_PROCESS: usize = 32;
/// `kChannelStreamProc`
const PROCESS_TYPE: i32 = 0;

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

pub(crate) fn reovim_system_save_string(
    tv: &Value,
    length: &mut isize,
    endnl: bool,
    crlf: bool,
) -> *mut u8 {
    *length = 0;
    if tv.kind == UNKNOWN {
        return ptr::null_mut();
    }
    let mut buf = [0u8; 65];
    if !matches!(tv.kind, LIST | NUMBER) {
        let Some(bytes) = ValueRef::from_value(tv).str_bytes(&mut buf) else {
            *length = -1;
            return ptr::null_mut();
        };
        *length = bytes.len() as isize;
        return duplicate_bytes(bytes);
    }
    if tv.kind == NUMBER {
        let Some(buf_nr) = TypvalRef::from_ref(tv).as_number() else {
            return ptr::null_mut();
        };
        let Some(live_buf) = find_buf_live(buf_nr as i32) else {
            hosts::reovim_system_missing_buffer(buf_nr);
            *length = -1;
            return ptr::null_mut();
        };
        let total_lines = live_buf.read(buf::LINES);
        if total_lines <= 0 {
            return ptr::null_mut();
        }
        let mut out = Vec::new();
        for line in 1..=total_lines {
            crate::storage::memline::with_buf_line(live_buf, line, |bytes| {
                append_serialized_line(&mut out, bytes, true, false);
            });
        }
        if out.is_empty() {
            return ptr::null_mut();
        }
        *length = out.len() as isize;
        return duplicate_bytes(&out);
    }
    let Some(lref) = safe_tv::list_ref(tv).map(ListRef::from_ref) else {
        return ptr::null_mut();
    };
    if lref.is_empty() {
        return ptr::null_mut();
    }
    let mut out = Vec::new();
    let last_idx = (lref.len() as usize).saturating_sub(1);
    for (idx, item_tv) in lref.iter().enumerate() {
        let bytes = ValueRef::from_value(item_tv.as_raw())
            .str_bytes(&mut buf)
            .unwrap_or(b"");
        append_serialized_line(&mut out, bytes, endnl || idx < last_idx, crlf);
    }
    *length = out.len() as isize;
    duplicate_bytes(&out)
}

pub(crate) fn reovim_system_argv(
    tv: &Value,
    command: Option<&mut std::ffi::CString>,
    executable: Option<&mut bool>,
) -> *mut *mut u8 {
    let mut buf = [0u8; 65];
    if tv.kind == STRING {
        let text = TypvalRef::from_ref(tv).to_cstr_or_empty(&mut buf);
        if let Some(cmd_out) = command {
            // SAFETY: `text` ends in a NUL and lives as long as `tv` and `buf`.
            *cmd_out = unsafe { CStr::from_ptr(text.cast()) }.to_owned();
        }
        // SAFETY: `text` is a valid NUL-terminated command string on the editor main thread.
        return unsafe { hosts::shell_build_argv(text, ptr::null()) };
    }
    if tv.kind != LIST {
        emit_system_diag(SystemDiag::ExpectedStringOrList);
        return ptr::null_mut();
    }
    let Some(lref) = safe_tv::list_ref(tv)
        .map(ListRef::from_ref)
        .filter(|l| !l.is_empty())
    else {
        emit_system_diag(SystemDiag::EmptyList);
        return ptr::null_mut();
    };
    let count = lref.len();
    let Some(first_cstr) = lref
        .iter()
        .next()
        .and_then(|v| safe_tv::get_string_buf(v.as_raw(), &mut buf))
    else {
        return ptr::null_mut();
    };
    let Some(program) = crate::filesystem::executable::executable_path(first_cstr) else {
        if let Some(exe_out) = executable {
            emit_system_diag(SystemDiag::NotExecutable(first_cstr));
            *exe_out = false;
        }
        return ptr::null_mut();
    };
    // SAFETY: `argv` owns `count + 1` elements allocated via `xcalloc`, `resolved` the first of them.
    unsafe {
        let resolved = duplicate_bytes(program.to_bytes());
        if let Some(cmd_out) = command {
            *cmd_out = program.to_owned();
        }
        let argv = crate::allocation::xcalloc(count as usize + 1, core::mem::size_of::<*mut u8>())
            .cast::<*mut u8>();
        let slots = core::slice::from_raw_parts_mut(argv, count as usize + 1);
        for (slot, item_tv) in slots.iter_mut().zip(lref.iter()) {
            let Some(bytes) = ValueRef::from_value(item_tv.as_raw()).str_bytes(&mut buf) else {
                hosts::shell_free_argv(argv);
                crate::allocation::xfree(resolved.cast());
                return ptr::null_mut();
            };
            *slot = duplicate_bytes(bytes);
        }
        crate::allocation::xfree(slots[0].cast());
        slots[0] = resolved;
        argv
    }
}

pub fn reovim_system_output(args: &mut [Value], ret: &mut Value, retlist: bool) {
    let profiling = reovim_base::editor_globals::do_profiling() == PROFILE_YES;
    ValueMut::from_value(ret).set_empty_string();
    if safe_tv::is_secure() {
        return;
    }
    let mut len = 0;
    let input = match args.get(1) {
        Some(arg1) => reovim_system_save_string(arg1, &mut len, false, false),
        None => ptr::null_mut(),
    };
    if len < 0 {
        assert!(input.is_null());
        return;
    }
    let mut executable = true;
    let argv = reovim_system_argv(&args[0], None, Some(&mut executable));
    let mut read = 0;
    let mut result = ptr::null_mut();
    // SAFETY: `argv` and optional `input` are owned C allocations passed to `os_system` on the main thread.
    unsafe {
        if argv.is_null() {
            if !executable {
                hosts::reovim_system_shell_error(-1);
            }
            crate::allocation::xfree(input.cast());
            return;
        }
        if reovim_base::option_values::VERBOSE.get() > 3 {
            let description = hosts::shell_argv_to_str(argv.cast());
            hosts::reovim_system_verbose_message(description);
            crate::allocation::xfree(description.cast());
        }
        let mut wait = 0u64;
        if profiling {
            wait = crate::profile_retired::prof_child_enter();
        }
        let status = hosts::os_system(argv, input, len as usize, &mut result, &mut read);
        if profiling {
            crate::profile_retired::prof_child_exit(wait);
        }
        crate::allocation::xfree(input.cast());
        hosts::reovim_system_shell_error(i64::from(status));
        if !result.is_null() {
            if retlist {
                let keep = args.get(2).map_or(0, |a| safe_tv::number_or_zero(a) as i32);
                let output = core::slice::from_raw_parts(result, read);
                *ret = crate::value::expression::bytes_to_lines(output, keep != 0).into();
                crate::allocation::xfree(result.cast());
            } else {
                let buf = core::slice::from_raw_parts_mut(result, read + 1);
                crate::text::replace_byte(&mut buf[..read], 0, 1);
                if CRNL {
                    strip_crnl_in_place(buf);
                }
                ValueMut::from_value(ret).set_owned_string(result);
            }
            return;
        }
    }
    if retlist {
        ValueMut::from_value(ret).alloc_list(0);
    } else {
        ValueMut::from_value(ret).set_bytes(b"");
    }
}

fn read_job_callbacks(
    options: &mut Dict,
    stdout: &mut Callback,
    stderr: &mut Callback,
    exit: &mut Callback,
) -> Option<()> {
    *stdout = options.callback(b"on_stdout")?;
    *stderr = options.callback(b"on_stderr")?;
    *exit = options.callback(b"on_exit")?;
    Some(())
}

pub(crate) fn reovim_system_job_callbacks(
    options: &mut Dict,
    stdout: &mut CallbackReader,
    stderr: &mut CallbackReader,
    exit: &mut Callback,
) -> bool {
    if read_job_callbacks(options, &mut stdout.callback, &mut stderr.callback, exit).is_none() {
        // SAFETY: the readers and `exit` are live; what was read before the error is given back.
        unsafe {
            hosts::reovim_channel_reader_free_native(stdout);
            hosts::reovim_channel_reader_free_native(stderr);
            crate::value::expression::callback_release(exit);
        }
        return false;
    }
    let dref = DictRef::from_ref(options);
    stdout.buffered = dref.get_number_def(b"stdout_buffered", 0) != 0;
    stderr.buffered = dref.get_number_def(b"stderr_buffered", 0) != 0;
    if stdout.buffered && stdout.callback.is_none() {
        stdout.dict = crate::value::DictHandle::new(options);
    }
    if stderr.buffered && stderr.callback.is_none() {
        stderr.dict = crate::value::DictHandle::new(options);
    }
    // The channel gives this reference back when the job is over.
    OwnedDict::share(options).into_raw();
    true
}

pub fn reovim_system_find_job(id: u64, show: bool) -> *mut u8 {
    // SAFETY: Looks up `Channel` by `id` on the main thread; non-null `channel` points to a live `Channel` struct.
    let (channel, is_proc, stopped) = unsafe {
        let channel = crate::event::channel::find(id).cast::<u8>();
        if channel.is_null() {
            (channel, false, true)
        } else {
            let is_proc = *channel.add(CHANNEL_TYPE).cast::<i32>() == PROCESS_TYPE;
            let process = channel
                .add(CHANNEL_PROCESS)
                .cast::<Option<reovim_state::event::proc::ProcId>>();
            let stopped = !is_proc || !reovim_state::event::proc::is_running(*process);
            (channel, is_proc, stopped)
        }
    };
    if channel.is_null() || !is_proc || stopped {
        if show {
            emit_system_diag(if !channel.is_null() && !is_proc {
                SystemDiag::NotAJob
            } else {
                SystemDiag::InvalidJob
            });
        }
        ptr::null_mut()
    } else {
        channel
    }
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
