//! Quickfix display bytes and callback ownership share the Native scratch buffers.
use super::{Entry, List, retired};
use crate::{
    garray::{self, GArray},
    value::{self, Callback, Payload, Value},
};
use core::{ffi::c_void, ptr};
pub(super) const BUFFER_NAME: usize = 176;
pub(super) const BUFFER_SHORT_NAME: usize = 168;
const PATH_FLAGS: u32 = 1;
unsafe fn values() -> &'static value::ValueHost {
    unsafe { &retired::reovim_value_host }
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn get() -> *mut GArray {
    unsafe {
        let array = (&raw mut retired::qfga).cast::<GArray>();
        if !retired::reovim_qf_render_initialized {
            retired::reovim_qf_render_initialized = true;
            garray::reovim_ga_init(values().array, array, 1, 256);
        }
        (*array).len = 0;
        array
    }
}
unsafe fn clear() {
    unsafe {
        let array = (&raw mut retired::qfga).cast::<GArray>();
        if (*array).maxlen > 1000 {
            garray::reovim_ga_clear(values().array, array);
        } else {
            (*array).len = 0;
        }
    }
}
unsafe fn format(gap: *mut GArray, mut text: *const u8) {
    unsafe {
        let arrays = values().array;
        let end = text.add(crate::text::length(text));
        while text < end {
            // Grow at the same boundaries as appending one byte at a time.
            garray::grow(arrays, gap, 1);
            let at = (*gap).data.add((*gap).len as usize);
            if *text == b'\n' {
                *at = b' ';
                (*gap).len += 1;
                text = text.add(1);
                while matches!(*text, b' ' | b'\t' | b'\n') {
                    text = text.add(1);
                }
            } else if matches!(*text.add(1), 0 | b'\n') {
                *at = *text;
                (*gap).len += 1;
                text = text.add(1);
            } else {
                let available = ((*gap).maxlen - (*gap).len) as usize;
                let limit = available.min(end.offset_from(text) as usize);
                let stop = crate::text::reovim_text_memscan(text, b'\n' as _, limit);
                let n = stop.offset_from(text) as usize;
                ptr::copy_nonoverlapping(text, at, n);
                (*gap).len += n as i32;
                text = stop;
            }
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
unsafe fn range(gap: *mut GArray, e: *const Entry) {
    unsafe {
        let mut output = [0u8; 64];
        let mut len = 0;
        let mut digits = [0; 11];
        let e = &*e;
        let mut add = |prefix: &[u8], n| {
            output[len..len + prefix.len()].copy_from_slice(prefix);
            len += prefix.len();
            let d = decimal(n, &mut digits);
            output[len..len + d.len()].copy_from_slice(d);
            len += d.len();
        };
        add(b"", e.line);
        if e.end_line > 0 && e.line != e.end_line {
            add(b"-", e.end_line);
        }
        if e.column > 0 {
            add(b" col ", e.column);
            if e.end_column > 0 && e.column != e.end_column {
                add(b"-", e.end_column);
            }
        }
        let io = &raw mut retired::IObuff;
        // Native IOSIZE is larger than the maximum four i32 fields plus separators.
        ptr::copy_nonoverlapping(output.as_ptr(), io, len);
        *io.add(len) = 0;
        garray::reovim_ga_concat_len(values().array, gap, io, len);
    }
}
unsafe fn types(c: i32, n: i32) -> *mut u8 {
    unsafe {
        let short_type = (&raw mut retired::reovim_qf_render_short).cast::<u8>();
        let prefix = match c {
            87 | 119 => c" warning".as_ptr().cast(),
            73 | 105 => c" info".as_ptr().cast(),
            78 | 110 => c" note".as_ptr().cast(),
            69 | 101 => c" error".as_ptr().cast(),
            0 if n > 0 => c" error".as_ptr().cast(),
            0 | 1 => c"".as_ptr().cast(),
            _ => {
                *short_type = b' ';
                *short_type.add(1) = c as u8;
                *short_type.add(2) = 0;
                short_type
            }
        };
        if n <= 0 {
            return prefix.cast_mut();
        }
        let len = crate::text::length(prefix);
        let out = (&raw mut retired::reovim_qf_render_number).cast::<u8>();
        ptr::copy_nonoverlapping(prefix, out, len);
        *out.add(len) = b' ';
        let mut digits = [0; 11];
        let number = decimal(n, &mut digits);
        let width = number.len().max(3);
        ptr::write_bytes(out.add(len + 1), b' ', width - number.len());
        ptr::copy_nonoverlapping(
            number.as_ptr(),
            out.add(len + 1 + width - number.len()),
            number.len(),
        );
        *out.add(len + 1 + width) = 0;
        out
    }
}
unsafe fn line(
    b: *mut c_void,
    n: i32,
    e: *const Entry,
    directory: *mut u8,
    custom: *const u8,
    first: bool,
) -> i32 {
    unsafe {
        let gap = get();
        let arrays = values().array;
        if !custom.is_null() && *custom != 0 {
            garray::reovim_ga_concat(arrays, gap, custom);
        } else {
            if !(*e).module.is_null() {
                garray::reovim_ga_concat(arrays, gap, (*e).module);
            } else if (*e).buffer != 0 {
                let error_buffer = value::window::reovim_buflist_findnr(
                    (*e).buffer,
                    &raw const retired::reovim_window_host,
                );
                if !error_buffer.is_null()
                    && !(*field::<*mut u8>(error_buffer, BUFFER_NAME)).is_null()
                {
                    if (*e).kind == 1 {
                        let tail = crate::paths::path_tail(*field(error_buffer, BUFFER_NAME));
                        garray::reovim_ga_concat(arrays, gap, tail);
                    } else {
                        let short = *field::<*mut u8>(error_buffer, BUFFER_SHORT_NAME);
                        if first
                            && (short.is_null()
                                || crate::paths::reovim_path_abs_name(short, PATH_FLAGS))
                        {
                            if *directory == 0 {
                                crate::filesystem::operations::reovim_os_dirname(directory, 4096);
                            }
                            retired::shorten_buf_fname(error_buffer, directory, false);
                        }
                        let name = if (*e).filename.is_null() {
                            *field(error_buffer, BUFFER_NAME)
                        } else {
                            (*e).filename
                        };
                        garray::reovim_ga_concat(arrays, gap, name);
                    }
                }
            }
            garray::reovim_ga_append(arrays, gap, b'|');
            if (*e).line > 0 {
                range(gap, e);
                garray::reovim_ga_concat(arrays, gap, types(i32::from((*e).kind), (*e).number));
            } else if !(*e).pattern.is_null() {
                format(gap, (*e).pattern);
            }
            garray::reovim_ga_append(arrays, gap, b'|');
            garray::reovim_ga_append(arrays, gap, b' ');
            format(
                gap,
                if (*gap).len > 3 {
                    crate::text::reovim_text_skipwhite((*e).text)
                } else {
                    (*e).text
                },
            );
        }
        garray::reovim_ga_append(arrays, gap, 0);
        i32::from(
            crate::storage::memline::reovim_ml_append_buffer(
                b,
                n,
                (*gap).data,
                (*gap).len,
                false,
                &raw const retired::reovim_memline_host,
            ) != 0,
        )
    }
}
unsafe fn callback(l: *mut List, win: i32, first: i32, last: i32) -> *mut value::List {
    unsafe {
        if retired::reovim_qf_render_recursive {
            return ptr::null_mut();
        }
        retired::reovim_qf_render_recursive = true;
        let mut result = ptr::null_mut();
        let cb: *mut Callback = if (*l).callback.kind != 0 {
            &raw mut (*l).callback
        } else {
            (&raw mut retired::qftf_cb).cast()
        };
        if (*cb).kind != 0 {
            let v = values();
            let d = value::reovim_tv_dict_alloc_lock(v, 2);
            for (key, n) in [
                (c"quickfix", i64::from((*l).kind == 0)),
                (c"winid", i64::from(win)),
                (c"id", i64::from((*l).id)),
                (c"start_idx", i64::from(first)),
                (c"end_idx", i64::from(last)),
            ] {
                value::reovim_tv_dict_add_nr(v, d, key.as_ptr().cast(), key.count_bytes(), n);
            }
            (*d).refs += 1;
            let mut argument = Value {
                kind: 5,
                lock: 0,
                data: Payload { dict: d },
            };
            let mut ret = core::mem::MaybeUninit::<Value>::uninit();
            retired::textlock += 1;
            if value::expression::evaluator::reovim_callback_call(
                &raw const retired::reovim_evaluator_host,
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
                value::clear_value(v, ret.as_mut_ptr());
            }
            retired::textlock -= 1;
            value::reovim_tv_dict_unref(v, d);
        }
        retired::reovim_qf_render_recursive = false;
        result
    }
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$t:ty),*) -> $r:ty, $func:ident) => {
        /// # Safety
        /// Native supplies live metadata, exclusive scratch storage and canonical services.
        pub unsafe extern "C" fn $name($($arg:$t),*) -> $r { unsafe { $func($($arg),*) } }
    };
}
export!(reovim_qf_render_get, () -> *mut GArray, get);
export!(reovim_qf_render_clear, () -> (), clear);
export!(reovim_qf_render_format, (gap:*mut GArray,text:*const u8) -> (), format);
export!(reovim_qf_render_range, (gap:*mut GArray,e:*const Entry) -> (), range);
export!(reovim_qf_render_types, (c:i32,n:i32) -> *mut u8, types);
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
    unsafe { line(b, n, e, directory, custom, first) }
}
export!(reovim_qf_render_callback, (l:*mut List,win:i32,first:i32,last:i32) -> *mut value::List, callback);
