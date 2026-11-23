//! Foldtext control keeps evaluator reentry, API values and Native allocator ownership.
use super::*;
use crate::{
    api::{extmark, helpers},
    decoration::{self, ApiData, ApiError, ApiObject, NativeVec, VirtChunk},
    value::{
        Value,
        expression::{
            evaluator::{
                self, EvaluatorHost,
                parser::{self, ScriptContext},
            },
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
#[repr(C)]
pub struct FoldTextHost {
    pub engine: *const engine::EngineHost,
    pub evaluator: *const EvaluatorHost,
    pub extmarks: *const extmark::Host,
    pub decorations: *const decoration::DecorationHost,
    pub text: *const TextHost,
    pub state: *mut TextState,
    pub context: *mut ScriptContext,
    pub did_emsg: *mut i32,
    pub emsg_off: *mut i32,
    pub expression: usize,
    pub script_context: usize,
    pub variables: [i32; 4],
    pub number: unsafe extern "C-unwind" fn(i32) -> i64,
    pub string: unsafe extern "C-unwind" fn(i32) -> *mut u8,
    pub printable: unsafe extern "C-unwind" fn(i32) -> bool,
    pub plural: unsafe extern "C-unwind" fn(bool, i32) -> *const u8,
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
unsafe fn marker(h: &FoldTextHost) -> &MarkerHost {
    unsafe { &*(*h.engine).marker }
}
unsafe fn query(h: &FoldTextHost) -> &QueryHost {
    unsafe { &*(*marker(h).mutation).query }
}
unsafe fn tree(h: &FoldTextHost) -> &Host {
    unsafe { &*(*query(h).control).tree }
}
unsafe fn window(h: &FoldTextHost) -> *mut c_void {
    unsafe { *(*query(h).control).current }
}
unsafe fn line(h: &FoldTextHost, lnum: i32) -> *mut u8 {
    unsafe { (marker(h).line)(*(*h.engine).current_buffer, lnum) }
}
unsafe fn free(h: &FoldTextHost, p: *mut u8) {
    unsafe {
        ((*tree(h).arrays).free)(p.cast());
    }
}
unsafe fn cleanup(h: &FoldTextHost, base: *mut u8) {
    unsafe {
        let m = marker(h);
        let w = window(h);
        let cms = white(*field::<*mut u8>(*(*h.engine).current_buffer, m.comment));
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
        parse_markers(m, w);
        let (mut did_start, mut did_end) = (false, false);
        let mut s = base;
        while *s != 0 {
            let mut len = if (*m.start_length == 0
                || *s == **field::<*mut u8>(window(h), m.markers))
                && marker_compare(s, *field::<*mut u8>(window(h), m.markers), *m.start_length) == 0
            {
                *m.start_length
            } else if (*m.end_length == 0 || *s == **m.end_marker)
                && marker_compare(s, *m.end_marker, *m.end_length) == 0
            {
                *m.end_length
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
                    (m.cluster_length)(s) as usize
                });
            }
        }
    }
}
unsafe fn get_text(
    h: &FoldTextHost,
    w: *mut c_void,
    first: i32,
    last: i32,
    info: FoldInfo,
    buf: *mut u8,
    vt: *mut NativeVec<VirtChunk>,
) -> *mut u8 {
    unsafe {
        let mut result = ptr::null_mut();
        let state = h.state;
        let saved_error = *h.did_emsg;
        if (*state).window.is_null()
            || (*state).window != w
            || (*state).line > first
            || (*state).line == 0
        {
            (*state).error = false;
        }
        if !(*state).error {
            *h.did_emsg = 0;
        }
        if **field::<*const u8>(w, h.expression) != 0 {
            let mut dashes = [b'-'; 22];
            let level = info.level.min(21);
            dashes[level as usize] = 0;
            ((*h.engine).set_number)(h.variables[0], first as i64);
            ((*h.engine).set_number)(h.variables[1], last as i64);
            evaluator::reovim_set_vim_var_string(
                h.evaluator,
                h.variables[2],
                dashes.as_ptr(),
                level as isize,
            );
            ((*h.engine).set_number)(h.variables[3], level as i64);
            if !(*state).error {
                let current = (*query(h).control).current.cast_mut();
                let saved_window = *current;
                let saved_context = *h.context;
                *current = w;
                *(*h.engine).current_buffer = *field(w, tree(h).buffer);
                *h.context = *field(w, h.script_context);
                *h.emsg_off += 1;
                let mut object = ApiObject {
                    kind: 0,
                    data: ApiData { integer: 0 },
                };
                parser::reovim_eval_foldtext(h.evaluator, w, ptr::addr_of_mut!(object).cast());
                if object.kind == 5 {
                    let mut error = ApiError {
                        kind: -1,
                        message: ptr::null_mut(),
                    };
                    *vt = extmark::reovim_api_parse_virt_text(
                        h.extmarks,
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
                *h.emsg_off -= 1;
                if result.is_null() || *h.did_emsg != 0 {
                    (*state).error = true;
                }
                *current = saved_window;
                *(*h.engine).current_buffer = *field(*current, tree(h).buffer);
                *h.context = saved_context;
            }
            (*state).line = first;
            (*state).window = w;
            evaluator::reovim_set_vim_var_string(h.evaluator, h.variables[2], ptr::null(), -1);
            if *h.did_emsg == 0 && saved_error != 0 {
                *h.did_emsg = saved_error;
            }
            if !result.is_null() {
                let mut p = result;
                while *p != 0 {
                    let len = if *p < 0x80 && *p.add(1) < 0x80 {
                        1
                    } else {
                        (marker(h).cluster_length)(p)
                    };
                    if len > 1 {
                        if !(h.printable)(crate::utf8::reovim_utf_ptr2char(p)) {
                            break;
                        }
                        p = p.add(len as usize);
                    } else if *p == b'\t' {
                        *p = b' ';
                        p = p.add(1);
                    } else if text::reovim_ptr2cells(h.text, p) > 1 {
                        break;
                    } else {
                        p = p.add(1);
                    }
                }
                if *p != 0 {
                    let translated = text::reovim_transstr(h.text, result, true);
                    free(h, result);
                    result = translated;
                }
            }
        }
        if result.is_null() {
            let count = last - first + 1;
            snprintf(buf, 51, (h.plural)(false, count), count);
            result = buf;
        }
        result
    }
}
unsafe fn builtin(h: &FoldTextHost, result: *mut Value) {
    unsafe {
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        let first = (h.number)(h.variables[0]) as i32;
        let last = (h.number)(h.variables[1]) as i32;
        let dashes = (h.string)(h.variables[2]);
        if first > 0 && last <= *field::<i32>(*(*h.engine).current_buffer, query(h).line_count) {
            let mut n = first;
            while n < last {
                if *white(line(h, n)) != 0 {
                    break;
                }
                n += 1;
            }
            let mut s = white(line(h, n));
            if *s == b'/' && (*s.add(1) == b'*' || *s.add(1) == b'/') {
                s = white(s.add(2));
                if *white(s) == 0 && n + 1 < last {
                    s = white(line(h, n + 1));
                    if *s == b'*' {
                        s = white(s.add(1));
                    }
                }
            }
            let count = last - first + 1;
            let fmt = (h.plural)(true, count);
            let text_length = garray::string_len(s);
            let size = garray::string_len(fmt) + garray::string_len(dashes) + 20 + text_length;
            let r = ((*tree(h).arrays).alloc)(size).cast::<u8>();
            snprintf(r, size, fmt, dashes, count);
            let prefix = garray::string_len(r);
            ptr::copy_nonoverlapping(s, r.add(prefix), text_length + 1);
            cleanup(h, r.add(prefix));
            (*result).data.string = r;
        }
    }
}
unsafe fn builtin_result(h: &FoldTextHost, args: *mut Value, result: *mut Value) {
    unsafe {
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        if (*h.state).entered {
            return;
        }
        (*h.state).entered = true;
        let n = reovim_tv_get_lnum((*h.evaluator).expression, args).max(0);
        let info = reovim_fold_info(window(h), n, query(h));
        if info.lines > 0 {
            let mut buf = [0u8; 51];
            let mut vt = NativeVec {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            };
            let mut text = get_text(
                h,
                window(h),
                n,
                n + info.lines - 1,
                info,
                buf.as_mut_ptr(),
                &mut vt,
            );
            if text == buf.as_mut_ptr() {
                let size = garray::string_len(text) + 1;
                let allocated = ((*tree(h).arrays).alloc)(size).cast::<u8>();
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
                        h.decorations,
                    );
                    if chunk.is_null() {
                        break;
                    }
                    let concatenated = text::reovim_concat_str(h.text, text, chunk);
                    free(h, text);
                    text = concatenated;
                }
            }
            decoration::reovim_clear_virttext(&mut vt, h.decorations);
            (*result).data.string = text;
        }
        (*h.state).entered = false;
    }
}
macro_rules! text_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
/// # Safety
/// Native host, state, window/options, values and buffers obey foldtext lifetime/ownership contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const FoldTextHost)->$ret{unsafe{$body(&*host,$($arg),*)}}
};}
text_export!(reovim_fold_text_cleanup,(s:*mut u8)->(),cleanup);
text_export!(reovim_fold_text,(w:*mut c_void,first:i32,last:i32,info:FoldInfo,buf:*mut u8,vt:*mut NativeVec<VirtChunk>)->*mut u8,get_text);
text_export!(reovim_fold_text_builtin,(result:*mut Value)->(),builtin);
text_export!(reovim_fold_text_result,(args:*mut Value,result:*mut Value)->(),builtin_result);
crate::foundations::layout!(
    reovim_fold_text_layout,
    FoldTextHost {
        engine,
        evaluator,
        extmarks,
        decorations,
        text,
        state,
        context,
        did_emsg,
        emsg_off,
        expression,
        script_context,
        variables,
        number,
        string,
        printable,
        plural
    },
    TextState {
        error,
        window,
        line,
        entered
    },
    ScriptContext{id,sequence,line,channel},
    NativeVec<VirtChunk>{size,capacity,items},
    VirtChunk{text,highlight},
    FoldInfo{line,level,low_level,lines}
);
