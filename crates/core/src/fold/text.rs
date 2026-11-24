//! Foldtext control keeps evaluator reentry, API values and Native allocator ownership.
use super::{retired, *};
use crate::{
    api::{extmark, helpers},
    decoration::{self, ApiData, ApiError, ApiObject, DecorationHost, NativeVec, VirtChunk},
    value::{
        Value,
        expression::{
            evaluator::{self, EvaluatorHost, parser},
            reovim_tv_get_lnum,
            text::{self, TextHost},
        },
    },
};
#[repr(C)]
pub struct TextState {
    pub error: bool,
    pub window: *mut c_void,
    pub line: i32,
    pub entered: bool,
}
unsafe extern "C" {
    fn snprintf(buf: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
unsafe fn white(p: *mut u8) -> *mut u8 {
    unsafe { crate::text::reovim_text_skipwhite(p) }
}
fn iswhite(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
unsafe fn query() -> &'static QueryHost {
    &retired::reovim_fold_query_host
}
unsafe fn tree() -> &'static Host {
    unsafe { &*(*query().control).tree }
}
unsafe fn window() -> *mut c_void {
    unsafe { *(*query().control).current }
}
unsafe fn evaluator_host() -> *const EvaluatorHost {
    (&raw const retired::reovim_evaluator_host).cast()
}
unsafe fn decorations_host() -> *const DecorationHost {
    (&raw const retired::reovim_decoration_host).cast()
}
unsafe fn text_host() -> *const TextHost {
    (&raw const retired::reovim_text_host).cast()
}
unsafe fn line(lnum: i32) -> *mut u8 {
    unsafe {
        retired::ml_get_buf(
            *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            lnum,
        )
    }
}
unsafe fn free(p: *mut u8) {
    unsafe {
        ((*tree().arrays).free)(p.cast());
    }
}
unsafe fn cleanup(base: *mut u8) {
    unsafe {
        let w = window();
        let cms = white(*field::<*mut u8>(
            *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            retired::B_P_CMS,
        ));
        let mut start_len = garray::string_len(cms);
        while start_len > 0 && iswhite(*cms.add(start_len - 1)) {
            start_len -= 1;
        }
        let mut end = marker_strstr(cms, c"%s".as_ptr().cast());
        let mut end_len = 0;
        if !end.is_null() {
            end_len = start_len.wrapping_sub(end.offset_from(cms) as usize);
            start_len = end.offset_from(cms) as usize;
            while start_len > 0 && iswhite(*cms.add(start_len - 1)) {
                start_len -= 1;
            }
            let after = white(end.add(2));
            end_len = end_len.wrapping_sub(after.offset_from(end) as usize);
            end = after;
        }
        parse_markers(w);
        let (mut did_start, mut did_end) = (false, false);
        let mut s = base;
        while *s != 0 {
            let mut len = if (retired::foldstartmarkerlen == 0
                || *s == **field::<*mut u8>(window(), retired::W_P_FMR))
                && marker_compare(
                    s,
                    *field::<*mut u8>(window(), retired::W_P_FMR),
                    retired::foldstartmarkerlen,
                ) == 0
            {
                retired::foldstartmarkerlen
            } else if (retired::foldendmarkerlen == 0 || *s == *retired::foldendmarker)
                && marker_compare(s, retired::foldendmarker, retired::foldendmarkerlen) == 0
            {
                retired::foldendmarkerlen
            } else {
                0
            };
            if len > 0 {
                if (*s.add(len)).is_ascii_digit() {
                    len += 1;
                }
                let mut p = s;
                while p > base && iswhite(*p.sub(1)) {
                    p = p.sub(1);
                }
                if p.offset_from(base) as usize >= start_len
                    && marker_compare(p.sub(start_len), cms, start_len) == 0
                {
                    len += s.offset_from(p) as usize + start_len;
                    s = p.sub(start_len);
                }
            } else if !end.is_null() {
                if !did_start
                    && start_len > 0
                    && *s == *cms
                    && marker_compare(s, cms, start_len) == 0
                {
                    len = start_len;
                    did_start = true;
                } else if !did_end
                    && end_len > 0
                    && *s == *end
                    && marker_compare(s, end, end_len) == 0
                {
                    len = end_len;
                    did_end = true;
                }
            }
            if len != 0 {
                while iswhite(*s.add(len)) {
                    len += 1;
                }
                ptr::copy(s.add(len), s, garray::string_len(s.add(len)) + 1);
            } else {
                s = s.add(if *s < 0x80 && *s.add(1) < 0x80 {
                    1
                } else {
                    retired::utfc_ptr2len(s) as usize
                });
            }
        }
    }
}
pub(super) unsafe fn get_text(
    w: *mut c_void,
    first: i32,
    last: i32,
    info: FoldInfo,
    buf: *mut u8,
    vt: *mut NativeVec<VirtChunk>,
) -> *mut u8 {
    unsafe {
        let mut result = ptr::null_mut();
        let state = &raw mut retired::reovim_fold_text_state;
        let saved_error = *(&raw const crate::startup::globals_retired::did_emsg).cast::<i32>();
        if (*state).window.is_null()
            || (*state).window != w
            || (*state).line > first
            || (*state).line == 0
        {
            (*state).error = false;
        }
        if !(*state).error {
            *(&raw mut crate::startup::globals_retired::did_emsg).cast::<i32>() = 0;
        }
        if **field::<*const u8>(w, retired::W_P_FDT) != 0 {
            let mut dashes = [b'-'; 22];
            let level = info.level.min(21);
            dashes[level as usize] = 0;
            retired::reovim_fold_native_set_number(retired::VV_FOLDSTART, first as i64);
            retired::reovim_fold_native_set_number(retired::VV_FOLDEND, last as i64);
            evaluator::reovim_set_vim_var_string(
                evaluator_host(),
                retired::VV_FOLDDASHES,
                dashes.as_ptr(),
                level as isize,
            );
            retired::reovim_fold_native_set_number(retired::VV_FOLDLEVEL, level as i64);
            if !(*state).error {
                let current = (*query().control).current.cast_mut();
                let saved_window = *current;
                let saved_context = *(&raw const crate::startup::globals_retired::current_sctx)
                    .cast::<crate::value::expression::evaluator::parser::ScriptContext>(
                );
                *current = w;
                *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>() =
                    *field(w, tree().buffer);
                *(&raw mut crate::startup::globals_retired::current_sctx)
                    .cast::<crate::value::expression::evaluator::parser::ScriptContext>() =
                    *field(w, retired::W_P_SCRIPT_CTX_FOLDTEXT);
                *(&raw mut crate::startup::globals_retired::emsg_off).cast::<i32>() += 1;
                let mut object = ApiObject {
                    kind: 0,
                    data: ApiData { integer: 0 },
                };
                parser::reovim_eval_foldtext(evaluator_host(), w, ptr::addr_of_mut!(object).cast());
                if object.kind == 5 {
                    let mut error = ApiError {
                        kind: -1,
                        message: ptr::null_mut(),
                    };
                    *vt = extmark::reovim_api_parse_virt_text(
                        object.data.array,
                        &mut error,
                        ptr::null_mut(),
                    );
                    if error.kind == -1 {
                        *buf = 0;
                        result = buf;
                    }
                    helpers::reovim_api_api_clear_error_native(&mut error);
                } else if object.kind == 4 {
                    result = object.data.string.data;
                    object = ApiObject {
                        kind: 0,
                        data: ApiData { integer: 0 },
                    };
                }
                helpers::reovim_api_api_free_object_native(object);
                *(&raw mut crate::startup::globals_retired::emsg_off).cast::<i32>() -= 1;
                if result.is_null()
                    || *(&raw const crate::startup::globals_retired::did_emsg).cast::<i32>() != 0
                {
                    (*state).error = true;
                }
                *current = saved_window;
                *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>() =
                    *field(*current, tree().buffer);
                *(&raw mut crate::startup::globals_retired::current_sctx)
                    .cast::<crate::value::expression::evaluator::parser::ScriptContext>() =
                    saved_context;
            }
            (*state).line = first;
            (*state).window = w;
            evaluator::reovim_set_vim_var_string(
                evaluator_host(),
                retired::VV_FOLDDASHES,
                ptr::null(),
                -1,
            );
            if *(&raw const crate::startup::globals_retired::did_emsg).cast::<i32>() == 0
                && saved_error != 0
            {
                *(&raw mut crate::startup::globals_retired::did_emsg).cast::<i32>() = saved_error;
            }
            if !result.is_null() {
                let mut p = result;
                while *p != 0 {
                    let len = if *p < 0x80 && *p.add(1) < 0x80 {
                        1
                    } else {
                        retired::utfc_ptr2len(p)
                    };
                    if len > 1 {
                        if !retired::vim_isprintc(crate::utf8::reovim_utf_ptr2char(p)) {
                            break;
                        }
                        p = p.add(len as usize);
                    } else if *p == b'\t' {
                        *p = b' ';
                        p = p.add(1);
                    } else if text::reovim_ptr2cells(text_host(), p) > 1 {
                        break;
                    } else {
                        p = p.add(1);
                    }
                }
                if *p != 0 {
                    let translated = text::reovim_transstr(text_host(), result, true);
                    free(result);
                    result = translated;
                }
            }
        }
        if result.is_null() {
            let count = last - first + 1;
            snprintf(
                buf,
                51,
                retired::reovim_fold_native_text_plural(false, count),
                count,
            );
            result = buf;
        }
        result
    }
}
pub(super) unsafe fn builtin(result: *mut Value) {
    unsafe {
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        let first = retired::reovim_fold_native_text_number(retired::VV_FOLDSTART) as i32;
        let last = retired::reovim_fold_native_text_number(retired::VV_FOLDEND) as i32;
        let dashes = retired::reovim_fold_native_text_string(retired::VV_FOLDDASHES);
        if first > 0
            && last
                <= *field::<i32>(
                    *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
                    query().line_count,
                )
        {
            let mut n = first;
            while n < last {
                if *white(line(n)) != 0 {
                    break;
                }
                n += 1;
            }
            let mut s = white(line(n));
            if *s == b'/' && (*s.add(1) == b'*' || *s.add(1) == b'/') {
                s = white(s.add(2));
                if *white(s) == 0 && n + 1 < last {
                    s = white(line(n + 1));
                    if *s == b'*' {
                        s = white(s.add(1));
                    }
                }
            }
            let count = last - first + 1;
            let fmt = retired::reovim_fold_native_text_plural(true, count);
            let text_length = garray::string_len(s);
            let size = garray::string_len(fmt) + garray::string_len(dashes) + 20 + text_length;
            let r = ((*tree().arrays).alloc)(size).cast::<u8>();
            snprintf(r, size, fmt, dashes, count);
            let prefix = garray::string_len(r);
            ptr::copy_nonoverlapping(s, r.add(prefix), text_length + 1);
            cleanup(r.add(prefix));
            (*result).data.string = r;
        }
    }
}
pub(super) unsafe fn builtin_result(args: *mut Value, result: *mut Value) {
    unsafe {
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        let state = &raw mut retired::reovim_fold_text_state;
        if (*state).entered {
            return;
        }
        (*state).entered = true;
        let n = reovim_tv_get_lnum((*evaluator_host()).expression, args).max(0);
        let info = reovim_fold_info(window(), n, query());
        if info.lines > 0 {
            let mut buf = [0u8; 51];
            let mut vt = NativeVec {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            };
            let mut text = get_text(
                window(),
                n,
                n + info.lines - 1,
                info,
                buf.as_mut_ptr(),
                &mut vt,
            );
            if text == buf.as_mut_ptr() {
                let size = garray::string_len(text) + 1;
                let allocated = ((*tree().arrays).alloc)(size).cast::<u8>();
                ptr::copy_nonoverlapping(text, allocated, size);
                text = allocated;
            }
            if vt.size > 0 {
                debug_assert_eq!(*text, 0);
                let mut i = 0;
                while i < vt.size {
                    let mut attr = 0;
                    let chunk = decoration::reovim_next_virt_text_chunk(
                        vt,
                        &mut i,
                        &mut attr,
                        decorations_host(),
                    );
                    if chunk.is_null() {
                        break;
                    }
                    let concatenated = text::reovim_concat_str(text_host(), text, chunk);
                    free(text);
                    text = concatenated;
                }
            }
            decoration::reovim_clear_virttext(&mut vt, decorations_host());
            (*result).data.string = text;
        }
        (*state).entered = false;
    }
}
