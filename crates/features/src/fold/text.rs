//! Foldtext control keeps evaluator reentry, API values and Native allocator ownership.
use super::{retired, *};
use crate::{
    decoration::{ApiData, ApiError, ApiObject, NativeVec, VirtChunk},
    value::Value,
};
#[repr(C)]
pub struct TextState {
    pub error: bool,
    pub window: *mut c_void,
    pub line: i32,
    pub entered: bool,
}
use crate::ffi::libc_ext::snprintf;
unsafe fn white(p: *mut u8) -> *mut u8 {
    unsafe { crate::text::reovim_text_skipwhite(p) }
}
fn iswhite(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

fn trim_ascii_white_start(mut s: &[u8]) -> &[u8] {
    while let Some(&b) = s.first() {
        if iswhite(b) {
            s = &s[1..];
        } else {
            break;
        }
    }
    s
}

fn trim_ascii_white_end(mut s: &[u8]) -> &[u8] {
    while let Some(&b) = s.last() {
        if iswhite(b) {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

#[derive(Debug, PartialEq, Eq)]
struct CommentStringParts<'a> {
    start: &'a [u8],
    end: Option<&'a [u8]>,
}

fn parse_commentstring(cms: &[u8]) -> CommentStringParts<'_> {
    let trimmed = trim_ascii_white_end(trim_ascii_white_start(cms));
    if let Some(pos) = trimmed.windows(2).position(|w| w == b"%s") {
        let start = trim_ascii_white_end(&trimmed[..pos]);
        let end = trim_ascii_white_start(&trimmed[pos + 2..]);
        CommentStringParts {
            start,
            end: Some(end),
        }
    } else {
        CommentStringParts {
            start: trimmed,
            end: None,
        }
    }
}

fn cleanup_fold_text_buf(
    buf: &mut [u8],
    cms: &[u8],
    start_marker: &[u8],
    end_marker: &[u8],
    char_len: impl Fn(&[u8]) -> usize,
) -> usize {
    let parts = parse_commentstring(cms);
    let mut cur_len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let (mut did_start, mut did_end) = (false, false);
    let mut i = 0;
    while i < cur_len {
        let tail = &buf[i..cur_len];
        let mut len = if tail.starts_with(start_marker) {
            start_marker.len()
        } else if tail.starts_with(end_marker) {
            end_marker.len()
        } else {
            0
        };
        if len > 0 {
            if i + len < cur_len && buf[i + len].is_ascii_digit() {
                len += 1;
            }
            let mut p = i;
            while p > 0 && iswhite(buf[p - 1]) {
                p -= 1;
            }
            if p >= parts.start.len() && &buf[p - parts.start.len()..p] == parts.start {
                len += (i - p) + parts.start.len();
                i = p - parts.start.len();
            }
        } else if let Some(end) = parts.end {
            if !did_start && !parts.start.is_empty() && tail.starts_with(parts.start) {
                len = parts.start.len();
                did_start = true;
            } else if !did_end && !end.is_empty() && tail.starts_with(end) {
                len = end.len();
                did_end = true;
            }
        }
        if len != 0 {
            while i + len < cur_len && iswhite(buf[i + len]) {
                len += 1;
            }
            buf.copy_within(i + len..cur_len, i);
            cur_len -= len;
            if cur_len < buf.len() {
                buf[cur_len] = 0;
            }
        } else {
            let next_byte = if i + 1 < cur_len { buf[i + 1] } else { 0 };
            let step = if buf[i] < 0x80 && next_byte < 0x80 {
                1
            } else {
                char_len(&buf[i..]).max(1)
            };
            i = (i + step).min(cur_len);
        }
    }
    cur_len
}

fn fold_dashes(level: i32) -> ([u8; 22], usize) {
    let mut dashes = [b'-'; 22];
    let len = level.clamp(0, 21) as usize;
    dashes[len] = 0;
    (dashes, len)
}

fn strip_c_comment_opener(line: &[u8]) -> (&[u8], bool) {
    let s = trim_ascii_white_start(line);
    if s.starts_with(b"/*") || s.starts_with(b"//") {
        (trim_ascii_white_start(&s[2..]), true)
    } else {
        (s, false)
    }
}

fn strip_c_comment_continuation(line: &[u8]) -> &[u8] {
    let s = trim_ascii_white_start(line);
    if let Some(rest) = s.strip_prefix(b"*") {
        trim_ascii_white_start(rest)
    } else {
        s
    }
}

unsafe fn window() -> *mut c_void {
    // SAFETY: Caller guarantees the current window pointer is initialized.
    unsafe { *super::host::current() }
}
unsafe fn line(lnum: i32) -> *mut u8 {
    // SAFETY: Caller guarantees `curbuf` is valid and `lnum` is in range.
    unsafe {
        retired::ml_get_buf(
            *crate::startup::globals_retired::curbuf
                .get()
                .cast_const()
                .cast::<*mut c_void>(),
            lnum,
        )
    }
}
unsafe fn free(p: *mut u8) {
    // SAFETY: Caller passes a pointer allocated by `reovim_base::array_host::alloc` or null.
    unsafe {
        reovim_base::array_host::free(p.cast());
    }
}
unsafe fn cleanup(base: *mut u8) {
    // SAFETY: Caller guarantees `base` is a mutable NUL-terminated buffer and `curbuf`/current window are valid.
    unsafe {
        let w = window();
        let cms_ptr = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::startup::globals_retired::curbuf
                .get()
                .cast_const()
                .cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::COMMENTSTRING);
        let cms = core::slice::from_raw_parts(cms_ptr, garray::string_len(cms_ptr));
        parse_markers(w);
        let start_ptr = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
            .field(reovim_state::typed_refs::win::FOLDMARKER);
        let start_marker =
            core::slice::from_raw_parts(start_ptr, *retired::foldstartmarkerlen.get());
        let end_ptr = *retired::foldendmarker.get();
        let end_marker = core::slice::from_raw_parts(end_ptr, *retired::foldendmarkerlen.get());
        let text_len = garray::string_len(base);
        let buf = core::slice::from_raw_parts_mut(base, text_len + 1);
        cleanup_fold_text_buf(buf, cms, start_marker, end_marker, |slice| {
            retired::utfc_ptr2len(slice.as_ptr()) as usize
        });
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
    // SAFETY: Caller guarantees `w`, `buf`, `vt`, and global foldtext state are valid.
    unsafe {
        let mut result = ptr::null_mut();
        let state = retired::reovim_fold_text_state.get();
        let saved_error = *crate::startup::globals_retired::did_emsg
            .get()
            .cast_const()
            .cast::<i32>();
        if (*state).window.is_null()
            || (*state).window != w
            || (*state).line > first
            || (*state).line == 0
        {
            (*state).error = false;
        }
        if !(*state).error {
            *crate::startup::globals_retired::did_emsg
                .get()
                .cast::<i32>() = 0;
        }
        if **reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::FOLDTEXT)
            .cast::<*const u8>()
            != 0
        {
            let (dashes, level) = fold_dashes(info.level);
            retired::reovim_fold_native_set_number(retired::VV_FOLDSTART, first as i64);
            retired::reovim_fold_native_set_number(retired::VV_FOLDEND, last as i64);
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
                retired::VV_FOLDDASHES,
                dashes.as_ptr(),
                level as isize,
            );
            retired::reovim_fold_native_set_number(retired::VV_FOLDLEVEL, level as i64);
            if !(*state).error {
                let current = super::host::current().cast_mut();
                let saved_window = *current;
                let saved_context = *crate::startup::globals_retired::current_sctx
                    .get()
                    .cast_const()
                    .cast::<crate::value::abi_types::ScriptContext>();
                *current = w;
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast::<*mut c_void>() =
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::BUFFER)
                        .cast();
                *crate::startup::globals_retired::current_sctx
                    .get()
                    .cast::<crate::value::abi_types::ScriptContext>() =
                    *field(w, retired::W_P_SCRIPT_CTX_FOLDTEXT);
                *crate::startup::globals_retired::emsg_off
                    .get()
                    .cast::<i32>() += 1;
                let mut object = ApiObject {
                    kind: 0,
                    data: ApiData { integer: 0 },
                };
                crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_foldtext(
                    w,
                    ptr::addr_of_mut!(object).cast(),
                );
                if object.kind == 5 {
                    let mut error = ApiError {
                        kind: -1,
                        message: ptr::null_mut(),
                    };
                    *vt = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_parse_virt_text(
                        object.data.array,
                        &mut error,
                        ptr::null_mut(),
                    );
                    if error.kind == -1 {
                        *buf = 0;
                        result = buf;
                    }
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native(
                        &mut error,
                    );
                } else if object.kind == 4 {
                    result = object.data.string.data;
                    object = ApiObject {
                        kind: 0,
                        data: ApiData { integer: 0 },
                    };
                }
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_free_object_native(object);
                *crate::startup::globals_retired::emsg_off
                    .get()
                    .cast::<i32>() -= 1;
                if result.is_null()
                    || *crate::startup::globals_retired::did_emsg
                        .get()
                        .cast_const()
                        .cast::<i32>()
                        != 0
                {
                    (*state).error = true;
                }
                *current = saved_window;
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast::<*mut c_void>() =
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*current)
                        .field(reovim_state::typed_refs::win::BUFFER)
                        .cast();
                *crate::startup::globals_retired::current_sctx
                    .get()
                    .cast::<crate::value::abi_types::ScriptContext>() = saved_context;
            }
            (*state).line = first;
            (*state).window = w;
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
                retired::VV_FOLDDASHES,
                ptr::null(),
                -1,
            );
            if *crate::startup::globals_retired::did_emsg
                .get()
                .cast_const()
                .cast::<i32>()
                == 0
                && saved_error != 0
            {
                *crate::startup::globals_retired::did_emsg
                    .get()
                    .cast::<i32>() = saved_error;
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
                    } else if crate::upcalls_l4_eval::reovim_upcall_l4e_t_ptr2cells(p) > 1 {
                        break;
                    } else {
                        p = p.add(1);
                    }
                }
                if *p != 0 {
                    let translated =
                        crate::upcalls_l4_eval::reovim_upcall_l4e_t_transstr(result, true);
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
    // SAFETY: Caller guarantees `result` is writable and `curbuf` and fold v: variables are valid.
    unsafe {
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        let first = retired::reovim_fold_native_text_number(retired::VV_FOLDSTART) as i32;
        let last = retired::reovim_fold_native_text_number(retired::VV_FOLDEND) as i32;
        let dashes = retired::reovim_fold_native_text_string(retired::VV_FOLDDASHES);
        if first > 0
            && last
                <= *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::startup::globals_retired::curbuf
                        .get()
                        .cast_const()
                        .cast::<*mut c_void>(),
                )
                .field(reovim_state::typed_refs::buf::LINES)
        {
            let mut n = first;
            while n < last {
                if *white(line(n)) != 0 {
                    break;
                }
                n += 1;
            }
            let raw_line = line(n);
            let line_slice = core::slice::from_raw_parts(raw_line, garray::string_len(raw_line));
            let (mut text_slice, was_comment) = strip_c_comment_opener(line_slice);
            if was_comment && text_slice.is_empty() && n + 1 < last {
                let next_raw = line(n + 1);
                let next_slice =
                    core::slice::from_raw_parts(next_raw, garray::string_len(next_raw));
                text_slice = strip_c_comment_continuation(next_slice);
            }
            let count = last - first + 1;
            let fmt = retired::reovim_fold_native_text_plural(true, count);
            let text_length = text_slice.len();
            let size = garray::string_len(fmt) + garray::string_len(dashes) + 20 + text_length;
            let r = reovim_base::array_host::alloc(size).cast::<u8>();
            snprintf(r, size, fmt, dashes, count);
            let prefix = garray::string_len(r);
            ptr::copy_nonoverlapping(text_slice.as_ptr(), r.add(prefix), text_length);
            *r.add(prefix + text_length) = 0;
            cleanup(r.add(prefix));
            (*result).data.string = r;
        }
    }
}
pub(super) unsafe fn builtin_result(args: *mut Value, result: *mut Value) {
    unsafe {
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        let state = retired::reovim_fold_text_state.get();
        if (*state).entered {
            return;
        }
        (*state).entered = true;
        let n = crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(args).max(0);
        let info = reovim_fold_info(window(), n);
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
                let allocated = reovim_base::array_host::alloc(size).cast::<u8>();
                ptr::copy_nonoverlapping(text, allocated, size);
                text = allocated;
            }
            if vt.size > 0 {
                debug_assert_eq!(*text, 0);
                let mut i = 0;
                while i < vt.size {
                    let mut attr = 0;
                    let chunk =
                        crate::upcalls_l4_display::reovim_upcall_l4d_decor_next_virt_text_chunk(
                            vt, &mut i, &mut attr,
                        );
                    if chunk.is_null() {
                        break;
                    }
                    let concatenated =
                        crate::upcalls_l4_eval::reovim_upcall_l4e_t_concat_str(text, chunk);
                    free(text);
                    text = concatenated;
                }
            }
            crate::upcalls_l4_display::reovim_upcall_l4d_decor_clear_virttext(&mut vt);
            (*result).data.string = text;
        }
        (*state).entered = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_commentstring_splits_delimiters_and_trims_whitespace() {
        assert_eq!(
            parse_commentstring(b"  /* %s */  "),
            CommentStringParts {
                start: b"/*",
                end: Some(b"*/"),
            }
        );
        assert_eq!(
            parse_commentstring(b" // %s "),
            CommentStringParts {
                start: b"//",
                end: Some(b""),
            }
        );
        assert_eq!(
            parse_commentstring(b"  #  "),
            CommentStringParts {
                start: b"#",
                end: None,
            }
        );
    }

    #[test]
    fn cleanup_fold_text_strips_markers_digits_and_comment_delimiters() {
        let mut buf = b"/* hello {{{1 world */ \0".to_vec();
        let len = cleanup_fold_text_buf(&mut buf, b"/* %s */", b"{{{", b"}}}", |_| 1);
        assert_eq!(&buf[..len], b"hello world ");
    }

    #[test]
    fn cleanup_fold_text_removes_preceding_comment_start_before_marker() {
        let mut buf = b"fn foo() // {{{2\0".to_vec();
        let len = cleanup_fold_text_buf(&mut buf, b"// %s", b"{{{", b"}}}", |_| 1);
        assert_eq!(&buf[..len], b"fn foo() ");
    }

    #[test]
    fn fold_dashes_clamps_level_and_nul_terminates() {
        let (buf, len) = fold_dashes(3);
        assert_eq!(len, 3);
        assert_eq!(&buf[..4], b"---\0");

        let (buf_max, len_max) = fold_dashes(99);
        assert_eq!(len_max, 21);
        assert_eq!(buf_max[21], 0);
    }

    #[test]
    fn strip_c_comment_helpers_handle_openers_and_continuations() {
        assert_eq!(
            strip_c_comment_opener(b"  /*  hello"),
            (b"hello".as_slice(), true)
        );
        assert_eq!(strip_c_comment_opener(b"\t//  "), (b"".as_slice(), true));
        assert_eq!(
            strip_c_comment_opener(b"  plain"),
            (b"plain".as_slice(), false)
        );
        assert_eq!(strip_c_comment_continuation(b"  *  body"), b"body");
        assert_eq!(strip_c_comment_continuation(b"  body"), b"body");
    }
}
