//! Quickfix display bytes and callback ownership use an owned `Vec<u8>` scratch buffer.
use super::{Entry, List, retired};
use crate::value::{self, Callback, Payload, Value};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
pub(super) const BUFFER_NAME: usize = 176;
const PATH_FLAGS: u32 = crate::paths::HOST_PATH_FLAGS;
const SCRATCH_INITIAL_CAP: usize = 256;
const SCRATCH_MAX_RETAIN_CAP: usize = 1000;
use crate::options::field;

/// Runs `f` with exclusive access to the main-thread quickfix scratch buffer.
#[inline]
fn with_scratch<R>(f: impl FnOnce(&mut Vec<u8>) -> R) -> R {
    // SAFETY: `qf_render_buf` is owned exclusively by the editor main thread and `f` does not re-enter.
    let buf = unsafe { &mut *retired::qf_render_buf.get() };
    f(buf)
}

/// Returns the cleared main-thread quickfix scratch buffer, reserving initial capacity on first use.
///
/// # Safety
/// Must be called exclusively on the editor main thread without overlapping borrows of `qf_render_buf`.
pub(super) unsafe fn scratch_buf() -> &'static mut Vec<u8> {
    // SAFETY: `qf_render_buf` is owned exclusively by the editor main thread.
    unsafe {
        let buf = &mut *retired::qf_render_buf.get();
        if buf.capacity() == 0 {
            buf.reserve(SCRATCH_INITIAL_CAP);
        }
        buf.clear();
        buf
    }
}

/// Clears the main-thread quickfix scratch buffer, releasing memory if it grew past 1000 bytes.
pub(super) fn scratch_clear() {
    with_scratch(|buf| {
        if buf.capacity() > SCRATCH_MAX_RETAIN_CAP {
            *buf = Vec::new();
        } else {
            buf.clear();
        }
    });
}

/// Releases the main-thread quickfix scratch buffer completely (used on editor teardown).
pub(super) fn scratch_release() {
    with_scratch(|buf| {
        *buf = Vec::new();
    });
}

/// Appends `input` into `out`, replacing each `\n` (plus any immediately following
/// `' '`, `'\t'`, or `'\n'`) with a single `' '` byte while preserving all other bytes verbatim.
pub(crate) fn append_collapsed_qf_text(out: &mut Vec<u8>, input: &[u8]) {
    out.reserve(input.len());
    let mut rest = input;
    while !rest.is_empty() {
        match rest.iter().position(|&b| b == b'\n') {
            Some(nl) => {
                out.extend_from_slice(&rest[..nl]);
                out.push(b' ');
                let mut next = nl + 1;
                while next < rest.len() && matches!(rest[next], b' ' | b'\t' | b'\n') {
                    next += 1;
                }
                rest = &rest[next..];
            }
            None => {
                out.extend_from_slice(rest);
                break;
            }
        }
    }
}

/// Appends a C-string's collapsed quickfix text into `out`.
///
/// # Safety
/// If `text` is non-null, it must point to a valid NUL-terminated C string.
pub(super) unsafe fn append_collapsed_cstr(out: &mut Vec<u8>, text: *const u8) {
    if text.is_null() {
        return;
    }
    // SAFETY: `text` is a valid NUL-terminated C string.
    let bytes = unsafe { CStr::from_ptr(text.cast()).to_bytes() };
    append_collapsed_qf_text(out, bytes);
}
// i32::MIN is representable after widening; no allocation or printf dispatch.
fn decimal(n: i32, out: &mut [u8; 11]) -> &[u8] {
    let mut magnitude = i64::from(n).unsigned_abs();
    let mut i = out.len();
    loop {
        i -= 1;
        out[i] = b'0' + (magnitude % 10) as u8;
        magnitude /= 10;
        if magnitude == 0 {
            break;
        }
    }
    if n < 0 {
        i -= 1;
        out[i] = b'-';
    }
    &out[i..]
}
/// Pure Safe Rust formatter for a quickfix entry's `line[-end_line][ col col[-end_col]]` range.
pub(crate) fn format_qf_range(
    line: i32,
    end_line: i32,
    column: i32,
    end_column: i32,
    output: &mut [u8; 64],
) -> usize {
    let mut len = 0;
    let mut digits = [0u8; 11];
    let mut add = |prefix: &[u8], n: i32| {
        output[len..len + prefix.len()].copy_from_slice(prefix);
        len += prefix.len();
        let d = decimal(n, &mut digits);
        output[len..len + d.len()].copy_from_slice(d);
        len += d.len();
    };
    add(b"", line);
    if end_line > 0 && line != end_line {
        add(b"-", end_line);
    }
    if column > 0 {
        add(b" col ", column);
        if end_column > 0 && column != end_column {
            add(b"-", end_column);
        }
    }
    len
}

/// Pure Safe Rust formatter for quickfix error type + optional padded error number.
pub(crate) fn format_qf_type_label(c: i32, n: i32, out: &mut [u8]) -> usize {
    let mut single = [b' ', c as u8];
    let prefix: &[u8] = match c {
        87 | 119 => b" warning",
        73 | 105 => b" info",
        78 | 110 => b" note",
        69 | 101 => b" error",
        0 if n > 0 => b" error",
        0 | 1 => b"",
        _ => {
            single[1] = c as u8;
            &single
        }
    };
    let mut len = prefix.len();
    out[..len].copy_from_slice(prefix);
    if n > 0 {
        out[len] = b' ';
        len += 1;
        let mut digits = [0u8; 11];
        let number = decimal(n, &mut digits);
        let width = number.len().max(3);
        let pad = width - number.len();
        out[len..len + pad].fill(b' ');
        len += pad;
        out[len..len + number.len()].copy_from_slice(number);
        len += number.len();
    }
    out[len] = 0;
    len
}

/// Pure Safe Rust helper appending a quickfix entry's `line[-end_line][ col col[-end_col]]` range.
pub(super) fn append_qf_range(out: &mut Vec<u8>, e: &Entry) {
    let mut buf = [0u8; 64];
    let len = format_qf_range(e.line, e.end_line, e.column, e.end_column, &mut buf);
    out.extend_from_slice(&buf[..len]);
}

/// # Safety
/// The entry strings and buffer are live; append retains Native line ownership.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_qf_render_line(
    _l: *mut List,
    b: *mut c_void,
    n: i32,
    e: *const Entry,
    directory: *mut u8,
    custom: *const u8,
    first: bool,
) -> i32 {
    // SAFETY: Caller passes valid main-thread buffer, quickfix entry, and optional C-string pointers.
    unsafe {
        let buf = scratch_buf();
        if !custom.is_null() && *custom != 0 {
            buf.extend_from_slice(CStr::from_ptr(custom.cast()).to_bytes());
        } else {
            let entry = &*e;
            if !entry.module.is_null() {
                buf.extend_from_slice(CStr::from_ptr(entry.module.cast()).to_bytes());
            } else if entry.buffer != 0 {
                let error_buffer = value::window::reovim_buflist_findnr(entry.buffer);
                if !error_buffer.is_null()
                    && !(*reovim_state::typed_refs::BufferRef::from_raw_unchecked(error_buffer)
                        .field(reovim_state::typed_refs::buf::FNAME))
                    .is_null()
                {
                    if entry.kind == 1 {
                        let tail = crate::paths::path_tail(*field(error_buffer, BUFFER_NAME));
                        buf.extend_from_slice(CStr::from_ptr(tail.cast()).to_bytes());
                    } else {
                        let short =
                            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(error_buffer)
                                .field(reovim_state::typed_refs::buf::SFNAME);
                        if first
                            && (short.is_null()
                                || crate::paths::reovim_path_abs_name(short, PATH_FLAGS))
                        {
                            if *directory == 0 {
                                crate::filesystem::operations::reovim_os_dirname(directory, 4096);
                            }
                            retired::shorten_buf_fname(error_buffer, directory, 0);
                        }
                        let name = if entry.filename.is_null() {
                            *field(error_buffer, BUFFER_NAME)
                        } else {
                            entry.filename
                        };
                        buf.extend_from_slice(CStr::from_ptr(name.cast()).to_bytes());
                    }
                }
            }
            buf.push(b'|');
            if entry.line > 0 {
                append_qf_range(buf, entry);
                let mut type_buf = [0u8; 32];
                let type_len =
                    format_qf_type_label(i32::from(entry.kind), entry.number, &mut type_buf);
                if type_len > 0 {
                    buf.extend_from_slice(&type_buf[..type_len]);
                }
            } else if !entry.pattern.is_null() {
                append_collapsed_cstr(buf, entry.pattern);
            }
            buf.push(b'|');
            buf.push(b' ');
            append_collapsed_cstr(
                buf,
                if buf.len() > 3 {
                    crate::text::reovim_text_skipwhite(entry.text)
                } else {
                    entry.text
                },
            );
        }
        buf.push(0);
        i32::from(
            crate::storage::memline::reovim_ml_append_buffer(
                b,
                n,
                buf.as_mut_ptr(),
                buf.len() as i32,
                false,
            ) != 0,
        )
    }
}

/// # Safety
/// Native supplies live metadata, exclusive scratch storage and canonical services.
pub unsafe extern "C" fn reovim_qf_render_callback(
    l: *mut List,
    win: i32,
    first: i32,
    last: i32,
) -> *mut value::List {
    // SAFETY: `l` is a valid quickfix `List*` and callback evaluation runs on the editor main thread.
    unsafe {
        if *retired::reovim_qf_render_recursive.get() {
            return ptr::null_mut();
        }
        *retired::reovim_qf_render_recursive.get() = true;
        let mut result = ptr::null_mut();
        let cb: *mut Callback = if (*l).callback.kind != 0 {
            &raw mut (*l).callback
        } else {
            retired::qftf_cb.get().cast()
        };
        if (*cb).kind != 0 {
            let d = value::reovim_tv_dict_alloc_lock(2);
            for (key, n) in [
                (c"quickfix", i64::from((*l).kind == 0)),
                (c"winid", i64::from(win)),
                (c"id", i64::from((*l).id)),
                (c"start_idx", i64::from(first)),
                (c"end_idx", i64::from(last)),
            ] {
                value::reovim_tv_dict_add_nr(d, key.as_ptr().cast(), key.count_bytes(), n);
            }
            (*d).refs += 1;
            let mut argument = Value {
                kind: 5,
                lock: 0,
                data: Payload { dict: d },
            };
            let mut ret = core::mem::MaybeUninit::<Value>::uninit();
            *retired::textlock_ptr() += 1;
            if crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(
                cb,
                1,
                &mut argument,
                ret.as_mut_ptr(),
            ) {
                if (*ret.as_ptr()).kind == 4 {
                    result = (*ret.as_ptr()).data.list;
                    if !result.is_null() {
                        (*result).refs += 1;
                    }
                }
                value::clear_value(ret.as_mut_ptr());
            }
            *retired::textlock_ptr() -= 1;
            value::reovim_tv_dict_unref(d);
        }
        *retired::reovim_qf_render_recursive.get() = false;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_qf_range_and_type_label_match_vim_format() {
        let mut buf = [0u8; 64];
        let n = format_qf_range(10, 0, 0, 0, &mut buf);
        assert_eq!(&buf[..n], b"10");
        let n = format_qf_range(10, 12, 3, 8, &mut buf);
        assert_eq!(&buf[..n], b"10-12 col 3-8");

        let mut tbuf = [0u8; 32];
        let n = format_qf_type_label(b'E' as i32, 42, &mut tbuf);
        assert_eq!(&tbuf[..n], b" error  42");
        let n = format_qf_type_label(b'W' as i32, 0, &mut tbuf);
        assert_eq!(&tbuf[..n], b" warning");
        let n = format_qf_type_label(b'X' as i32, 7, &mut tbuf);
        assert_eq!(&tbuf[..n], b" X   7");
        let n = format_qf_type_label(0, 0, &mut tbuf);
        assert_eq!(&tbuf[..n], b"");
    }

    #[test]
    fn collapse_qf_text_replaces_newlines_and_following_ws() {
        let collapse = |input: &[u8]| {
            let mut out = Vec::new();
            append_collapsed_qf_text(&mut out, input);
            out
        };
        assert_eq!(collapse(b""), b"");
        assert_eq!(collapse(b"plain error"), b"plain error");
        assert_eq!(collapse(b"line1\n  \t\nline2"), b"line1 line2");
        assert_eq!(collapse(b"\n\t lead\ntrail\n"), b" lead trail ");
        assert_eq!(collapse(&[0xfe, b'\n', b' ', 0xff]), &[0xfe, b' ', 0xff]);
    }
}
