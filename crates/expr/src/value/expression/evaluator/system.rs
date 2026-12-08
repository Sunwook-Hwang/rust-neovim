//! Shell argument construction and byte serialization preserve Vim value contracts.
use super::retired::hosts;
use super::*;
use crate::allocation::xmemdupz;
use core::ffi::CStr;
use reovim_features::safe_facade::{DictRef, ListRef, TypvalRef};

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

/// # Safety
/// Native storage, platform services and ownership obey pinned system contracts.
pub unsafe extern "C" fn reovim_system_save_string(
    _host: *const SystemHost,
    tv: *mut Value,
    length: *mut isize,
    endnl: bool,
    crlf: bool,
) -> *mut u8 {
    // SAFETY: Caller supplies valid `tv` and writable `length` on the editor main thread.
    unsafe {
        *length = 0;
        if (*tv).kind == UNKNOWN {
            return ptr::null_mut();
        }
        let mut buf = [0u8; 65];
        if !matches!((*tv).kind, LIST | NUMBER) {
            let Some(text) = TypvalRef::from_ref(&*tv).to_cstr_ptr(&mut buf) else {
                *length = -1;
                return ptr::null_mut();
            };
            let len = CStr::from_ptr(text.cast()).to_bytes().len();
            *length = len as isize;
            return xmemdupz(text.cast(), len);
        }
        if (*tv).kind == NUMBER {
            let b = hosts::buflist_findnr((*tv).data.number as i32);
            if b.is_null() {
                hosts::reovim_system_missing_buffer((*tv).data.number);
                *length = -1;
                return ptr::null_mut();
            }
            let total_lines = hosts::reovim_system_lines(b);
            if total_lines <= 0 {
                return ptr::null_mut();
            }
            let mut out = Vec::new();
            for line in 1..=total_lines {
                let text = crate::storage::memline::native::ml_get_buf(b, line);
                let bytes = CStr::from_ptr(text.cast()).to_bytes();
                append_serialized_line(&mut out, bytes, true, false);
            }
            if out.is_empty() {
                return ptr::null_mut();
            }
            *length = out.len() as isize;
            return xmemdupz(out.as_ptr().cast(), out.len());
        }
        let Some(lref) = ListRef::from_ptr((*tv).data.list) else {
            return ptr::null_mut();
        };
        if lref.is_empty() {
            return ptr::null_mut();
        }
        let mut out = Vec::new();
        let last_idx = (lref.len() as usize).saturating_sub(1);
        for (idx, item_tv) in lref.iter().enumerate() {
            let text = item_tv.to_cstr_or_empty(&mut buf);
            let bytes = CStr::from_ptr(text.cast()).to_bytes();
            append_serialized_line(&mut out, bytes, endnl || idx < last_idx, crlf);
        }
        *length = out.len() as isize;
        xmemdupz(out.as_ptr().cast(), out.len())
    }
}

/// # Safety
/// Native storage, platform services and ownership obey pinned system contracts.
pub unsafe extern "C" fn reovim_system_argv(
    _host: *const SystemHost,
    tv: *mut Value,
    command: *mut *const u8,
    executable: *mut bool,
) -> *mut *mut u8 {
    // SAFETY: Caller supplies valid `tv` and optional output pointers on the editor main thread.
    unsafe {
        let mut buf = [0u8; 65];
        if (*tv).kind == STRING {
            let text = TypvalRef::from_ref(&*tv).to_cstr_or_empty(&mut buf);
            if !command.is_null() {
                *command = text;
            }
            return hosts::shell_build_argv(text, ptr::null());
        }
        if (*tv).kind != LIST {
            hosts::reovim_system_diagnostic(0, c"expected String or List".as_ptr().cast());
            return ptr::null_mut();
        }
        let list = (*tv).data.list;
        let count = ListRef::from_ptr(list).map_or(0, |l| l.len());
        if count == 0 {
            hosts::reovim_system_diagnostic(1, ptr::null());
            return ptr::null_mut();
        }
        let first = TypvalRef::from_ref(&(*(*list).first).value).to_cstr_ptr(&mut buf);
        let mut resolved = ptr::null_mut();
        let Some(first_ptr) = first else {
            return ptr::null_mut();
        };
        if !crate::filesystem::executable::reovim_os_can_exe(first_ptr, &mut resolved, true) {
            if !executable.is_null() {
                hosts::reovim_system_diagnostic(2, first_ptr);
                *executable = false;
            }
            return ptr::null_mut();
        }
        if !command.is_null() {
            *command = resolved;
        }
        let argv = crate::allocation::xcalloc(count as usize + 1, core::mem::size_of::<*mut u8>())
            .cast::<*mut u8>();
        for (i, item_tv) in ListRef::from_ref(&*list).iter().enumerate() {
            let Some(text) = item_tv.to_cstr_ptr(&mut buf) else {
                hosts::shell_free_argv(argv);
                crate::allocation::xfree(resolved.cast());
                return ptr::null_mut();
            };
            *argv.add(i) = xmemdupz(text.cast(), CStr::from_ptr(text.cast()).to_bytes().len());
        }
        crate::allocation::xfree((*argv).cast());
        *argv = resolved;
        argv
    }
}

/// # Safety
/// Native storage, platform services and ownership obey pinned system contracts.
pub unsafe extern "C" fn reovim_system_output(
    host: *const SystemHost,
    args: *mut Value,
    ret: *mut Value,
    retlist: bool,
) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the editor main thread.
    unsafe {
        let profiling = reovim_base::editor_globals::do_profiling() == PROFILE_YES;
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        if crate::value::expression::evaluator::eval_host::secure() {
            return;
        }
        let mut len = 0;
        let input = reovim_system_save_string(host, args.add(1), &mut len, false, false);
        if len < 0 {
            assert!(input.is_null());
            return;
        }
        let mut executable = true;
        let argv = reovim_system_argv(host, args, ptr::null_mut(), &mut executable);
        if argv.is_null() {
            if !executable {
                hosts::reovim_system_shell_error(-1);
            }
            crate::allocation::xfree(input.cast());
            return;
        }
        if hosts::p_verbose() > 3 {
            let description = hosts::shell_argv_to_str(argv.cast());
            hosts::reovim_system_verbose_message(description);
            crate::allocation::xfree(description.cast());
        }
        let mut wait = core::mem::MaybeUninit::<u64>::uninit();
        if profiling {
            crate::profile_retired::prof_child_enter(wait.as_mut_ptr());
        }
        let mut read = 0;
        let mut result = ptr::null_mut();
        let status = hosts::os_system(argv, input, len as usize, &mut result, &mut read);
        if profiling {
            crate::profile_retired::prof_child_exit(wait.as_mut_ptr());
        }
        crate::allocation::xfree(input.cast());
        hosts::reovim_system_shell_error(i64::from(status));
        if result.is_null() {
            if retlist {
                crate::value::reovim_tv_list_alloc_ret(ret, 0);
            } else {
                (*ret).data.string = xmemdupz(c"".as_ptr().cast(), 0);
            }
            return;
        }
        if retlist {
            let keep = if (*args.add(1)).kind != UNKNOWN && (*args.add(2)).kind != UNKNOWN {
                crate::value::reovim_tv_get_number_chk(args.add(2), ptr::null_mut()) as i32
            } else {
                0
            };
            let list = crate::value::expression::reovim_string_to_list(result, read, keep != 0);
            (*ret).data.list = list;
            if !list.is_null() {
                (*list).refs += 1;
            }
            (*ret).kind = LIST;
            crate::allocation::xfree(result.cast());
        } else {
            crate::text::reovim_text_memsub(result, 0, 1, read);
            if CRNL {
                let buf = core::slice::from_raw_parts_mut(result, read + 1);
                strip_crnl_in_place(buf);
            }
            (*ret).data.string = result;
        }
    }
}

/// # Safety
/// Native storage, platform services and ownership obey pinned system contracts.
pub unsafe extern "C" fn reovim_f_system(
    host: *const SystemHost,
    args: *mut Value,
    ret: *mut Value,
) {
    // SAFETY: Forwards validated builtin arguments to `reovim_system_output`.
    unsafe { reovim_system_output(host, args, ret, false) }
}

/// # Safety
/// Native storage, platform services and ownership obey pinned system contracts.
pub unsafe extern "C" fn reovim_f_systemlist(
    host: *const SystemHost,
    args: *mut Value,
    ret: *mut Value,
) {
    // SAFETY: Forwards validated builtin arguments to `reovim_system_output`.
    unsafe { reovim_system_output(host, args, ret, true) }
}

/// # Safety
/// Native storage, platform services and ownership obey pinned system contracts.
pub unsafe extern "C" fn reovim_system_job_callbacks(
    _host: *const SystemHost,
    options: *mut Dict,
    stdout: *mut CallbackReader,
    stderr: *mut CallbackReader,
    exit: *mut Callback,
) -> bool {
    // SAFETY: Caller supplies valid `options`, `stdout`, `stderr`, and `exit` pointers.
    unsafe {
        if crate::value::reovim_tv_dict_get_callback(
            options,
            c"on_stdout".as_ptr().cast(),
            9,
            ptr::addr_of_mut!((*stdout).callback),
        ) && crate::value::reovim_tv_dict_get_callback(
            options,
            c"on_stderr".as_ptr().cast(),
            9,
            ptr::addr_of_mut!((*stderr).callback),
        ) && crate::value::reovim_tv_dict_get_callback(
            options,
            c"on_exit".as_ptr().cast(),
            7,
            exit,
        ) {
            let dref = DictRef::from_ref(&*options);
            (*stdout).buffered = dref.get_number_def(c"stdout_buffered", 0) != 0;
            (*stderr).buffered = dref.get_number_def(c"stderr_buffered", 0) != 0;
            if (*stdout).buffered && (*stdout).callback.kind == 0 {
                (*stdout).dict = options;
            }
            if (*stderr).buffered && (*stderr).callback.kind == 0 {
                (*stderr).dict = options;
            }
            (*options).refs += 1;
            true
        } else {
            hosts::reovim_channel_reader_free_native(stdout);
            hosts::reovim_channel_reader_free_native(stderr);
            crate::value::expression::reovim_callback_free(exit);
            false
        }
    }
}

/// # Safety
/// Native storage, platform services and ownership obey pinned system contracts.
pub unsafe extern "C" fn reovim_system_find_job(
    _host: *const SystemHost,
    id: u64,
    show: bool,
) -> *mut u8 {
    // SAFETY: Global `channels` map is initialized on the editor main thread.
    unsafe {
        let channels = hosts::channels.get().cast::<crate::maps::Map>();
        let empty = ptr::null_mut::<u8>();
        let slot = crate::maps::reovim_map_get(
            channels,
            ptr::addr_of!(id).cast(),
            8,
            1,
            core::mem::size_of::<*mut u8>(),
            ptr::addr_of!(empty).cast(),
        );
        let channel = *slot.cast::<*mut u8>();
        if channel.is_null()
            || *channel.add(CHANNEL_TYPE).cast::<i32>() != PROCESS_TYPE
            || hosts::proc_is_stopped(channel.add(CHANNEL_PROCESS).cast())
        {
            if show {
                hosts::reovim_system_diagnostic(
                    if !channel.is_null()
                        && *channel.add(CHANNEL_TYPE).cast::<i32>() != PROCESS_TYPE
                    {
                        3
                    } else {
                        4
                    },
                    ptr::null(),
                );
            }
            ptr::null_mut()
        } else {
            channel
        }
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
