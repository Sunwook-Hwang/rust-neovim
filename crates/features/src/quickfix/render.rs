//! Quickfix display bytes and callback ownership share the Native scratch buffers.
use super::{Entry, List, retired};
use crate::{
    garray::{self, GArray},
    value::{self, Callback, Payload, Value},
};
use core::{ffi::c_void, ptr};
pub(super) const BUFFER_NAME: usize = 176;
const PATH_FLAGS: u32 = crate::paths::HOST_PATH_FLAGS;
use crate::options::field;
/// # Safety
/// Editor-thread scratch `GArray` is initialized once and reused exclusively on the main thread.
pub unsafe extern "C" fn reovim_qf_render_get() -> *mut GArray {
    // SAFETY: `qfga` and `reovim_qf_render_initialized` are main-thread quickfix scratch statics.
    unsafe {
        let array = retired::qfga.get().cast::<GArray>();
        if !*retired::reovim_qf_render_initialized.get() {
            *retired::reovim_qf_render_initialized.get() = true;
            garray::reovim_ga_init(array, 1, 256);
        }
        (*array).len = 0;
        array
    }
}

/// # Safety
/// Editor-thread scratch `GArray` is owned exclusively on the main thread.
pub unsafe extern "C" fn reovim_qf_render_clear() {
    // SAFETY: `qfga` is a main-thread quickfix scratch `GArray`.
    unsafe {
        let array = retired::qfga.get().cast::<GArray>();
        if (*array).maxlen > 1000 {
            garray::reovim_ga_clear(array);
        } else {
            (*array).len = 0;
        }
    }
}

/// Pure Safe Rust quickfix text normalizer: replaces each `\n` (plus any immediately following
/// `' '`, `'\t'`, or `'\n'`) with a single `' '` byte while preserving all other bytes verbatim.
pub(crate) fn collapse_qf_text(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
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
    out
}

/// # Safety
/// `gap` is a valid initialized `GArray` and `text` is a valid NUL-terminated C string.
pub unsafe extern "C" fn reovim_qf_render_format(gap: *mut GArray, text: *const u8) {
    if text.is_null() {
        return;
    }
    // SAFETY: `text` is a valid NUL-terminated C string; `gap` is a valid byte `GArray`.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        let collapsed = collapse_qf_text(bytes);
        if !collapsed.is_empty() {
            garray::reovim_ga_concat_len(gap, collapsed.as_ptr(), collapsed.len());
        }
    }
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

/// # Safety
/// `gap` and `e` are valid main-thread quickfix pointers.
pub unsafe extern "C" fn reovim_qf_render_range(gap: *mut GArray, e: *const Entry) {
    // SAFETY: `gap` and `e` are valid main-thread pointers; `IOSIZE > 64`.
    unsafe {
        let mut output = [0u8; 64];
        let e = &*e;
        let len = format_qf_range(e.line, e.end_line, e.column, e.end_column, &mut output);
        let io = retired::iobuff_ptr();
        ptr::copy_nonoverlapping(output.as_ptr(), io, len);
        *io.add(len) = 0;
        garray::reovim_ga_concat_len(gap, io, len);
    }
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
        let gap = reovim_qf_render_get();
        if !custom.is_null() && *custom != 0 {
            garray::reovim_ga_concat(gap, custom);
        } else {
            if !(*e).module.is_null() {
                garray::reovim_ga_concat(gap, (*e).module);
            } else if (*e).buffer != 0 {
                let error_buffer = value::window::reovim_buflist_findnr((*e).buffer);
                if !error_buffer.is_null()
                    && !(*reovim_state::typed_refs::BufferRef::from_raw_unchecked(error_buffer)
                        .field(reovim_state::typed_refs::buf::FNAME))
                    .is_null()
                {
                    if (*e).kind == 1 {
                        let tail = crate::paths::path_tail(*field(error_buffer, BUFFER_NAME));
                        garray::reovim_ga_concat(gap, tail);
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
                        let name = if (*e).filename.is_null() {
                            *field(error_buffer, BUFFER_NAME)
                        } else {
                            (*e).filename
                        };
                        garray::reovim_ga_concat(gap, name);
                    }
                }
            }
            garray::reovim_ga_append(gap, b'|');
            if (*e).line > 0 {
                reovim_qf_render_range(gap, e);
                let mut type_buf = [0u8; 32];
                let type_len =
                    format_qf_type_label(i32::from((*e).kind), (*e).number, &mut type_buf);
                if type_len > 0 {
                    garray::reovim_ga_concat_len(gap, type_buf.as_ptr(), type_len);
                }
            } else if !(*e).pattern.is_null() {
                reovim_qf_render_format(gap, (*e).pattern);
            }
            garray::reovim_ga_append(gap, b'|');
            garray::reovim_ga_append(gap, b' ');
            reovim_qf_render_format(
                gap,
                if (*gap).len > 3 {
                    crate::text::reovim_text_skipwhite((*e).text)
                } else {
                    (*e).text
                },
            );
        }
        garray::reovim_ga_append(gap, 0);
        i32::from(
            crate::storage::memline::reovim_ml_append_buffer(b, n, (*gap).data, (*gap).len, false)
                != 0,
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
        assert_eq!(collapse_qf_text(b""), b"");
        assert_eq!(collapse_qf_text(b"plain error"), b"plain error");
        assert_eq!(collapse_qf_text(b"line1\n  \t\nline2"), b"line1 line2");
        assert_eq!(collapse_qf_text(b"\n\t lead\ntrail\n"), b" lead trail ");
        assert_eq!(
            collapse_qf_text(&[0xfe, b'\n', b' ', 0xff]),
            &[0xfe, b' ', 0xff]
        );
    }
}
