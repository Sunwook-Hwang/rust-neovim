//! Foldtext control keeps evaluator reentry, API values and Native allocator ownership.
use super::{retired, *};
use crate::value::TypedPayload;
use crate::{
    decoration::{ApiData, ApiError, ApiObject, NativeVec, VirtChunk},
    value::Value,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct TextState {
    pub error: bool,
    pub window: *mut c_void,
    pub line: i32,
    pub entered: bool,
}
impl Default for TextState {
    fn default() -> Self {
        Self {
            error: false,
            window: ptr::null_mut(),
            line: 0,
            entered: false,
        }
    }
}
use crate::text::reovim_text_skipwhite as white;
use std::io::Write as _;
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

fn sanitize_fold_text_in_place(
    buf: &mut [u8],
    cluster_len: impl Fn(&[u8]) -> usize,
    is_printable_multibyte: impl Fn(&[u8]) -> bool,
    is_multicell_byte: impl Fn(&[u8]) -> bool,
) -> bool {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let mut i = 0;
    while i < end {
        let next = if i + 1 < end { buf[i + 1] } else { 0 };
        let len = if buf[i] < 0x80 && next < 0x80 {
            1
        } else {
            cluster_len(&buf[i..]).max(1)
        };
        if len > 1 {
            if !is_printable_multibyte(&buf[i..]) {
                return true;
            }
            i = (i + len).min(end);
        } else if buf[i] == b'\t' {
            buf[i] = b' ';
            i += 1;
        } else if is_multicell_byte(&buf[i..]) {
            return true;
        } else {
            i += 1;
        }
    }
    false
}

fn format_default_fold_text(out: &mut [u8], count: i32) {
    let Some(body_len) = out.len().checked_sub(1) else {
        return;
    };
    let mut cursor = &mut out[..body_len];
    let tail = if count == 1 { "" } else { "s" };
    let sp = if count == 1 { "" } else { " " };
    let _ = write!(cursor, "+--{count:3} line{tail} folded{sp}");
    let written = body_len - cursor.len();
    out[written] = 0;
}

fn build_builtin_fold_text(dashes: &[u8], count: i32, text: &[u8]) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(dashes.len() + text.len() + 24);
    out.extend_from_slice(b"+-");
    out.extend_from_slice(dashes);
    let suffix = if count == 1 { "line" } else { "lines" };
    let _ = write!(out, "{count:3} {suffix}: ");
    let prefix = out.len();
    out.extend_from_slice(text);
    out.push(0);
    (out, prefix)
}

fn window() -> *mut c_void {
    reovim_base::live_state::current_window_ptr()
}
fn line(lnum: i32) -> *mut u8 {
    crate::storage::memline::native::ml_get(lnum)
}
fn cleanup(buf: &mut [u8]) {
    let Some(live_buf) = reovim_base::live_state::current_buffer() else {
        return;
    };
    let Some(live_win) = reovim_base::live_state::current_window() else {
        return;
    };
    let cms = live_buf.read_cstr_bytes(reovim_state::typed_refs::buf::COMMENTSTRING);
    parse_markers(live_win);
    let (start_marker, end_marker) = fold_marker_slices(live_win);
    let arabic = reovim_base::live_state::arabic_shaping();
    cleanup_fold_text_buf(buf, cms, start_marker, end_marker, |slice| {
        reovim_base::diff_text::cluster_slice(slice, arabic)
    });
}
pub(super) fn get_text(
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
        let mut state = retired::text_state();
        let saved_error = reovim_base::editor_globals::did_emsg();
        if state.window.is_null() || state.window != w || state.line > first || state.line == 0 {
            state.error = false;
            retired::set_text_state(state);
        }
        if !state.error {
            reovim_base::editor_globals::set_did_emsg(0);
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
            if !state.error {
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
                reovim_base::editor_globals::add_emsg_off(1);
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
                reovim_base::editor_globals::add_emsg_off(-(1));
                if result.is_null() || reovim_base::editor_globals::did_emsg() != 0 {
                    retired::update_text_state(|s| s.error = true);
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
            retired::update_text_state(|s| {
                s.line = first;
                s.window = w;
            });
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
                retired::VV_FOLDDASHES,
                ptr::null(),
                -1,
            );
            if reovim_base::editor_globals::did_emsg() == 0 && saved_error != 0 {
                reovim_base::editor_globals::set_did_emsg(saved_error);
            }
            if !result.is_null() {
                let arabic = reovim_base::live_state::arabic_shaping();
                let text_buf =
                    core::slice::from_raw_parts_mut(result, garray::string_len(result) + 1);
                let needs_translate = sanitize_fold_text_in_place(
                    text_buf,
                    |slice| reovim_base::diff_text::cluster_slice(slice, arabic),
                    |slice| retired::vim_isprintc(crate::utf8::reovim_utf_ptr2char(slice.as_ptr())),
                    |slice| {
                        crate::upcalls_l4_eval::reovim_upcall_l4e_t_ptr2cells(slice.as_ptr()) > 1
                    },
                );
                if needs_translate {
                    let translated =
                        crate::upcalls_l4_eval::reovim_upcall_l4e_t_transstr(result, true);
                    reovim_base::array_host::free(result.cast());
                    result = translated;
                }
            }
        }
        if result.is_null() {
            let count = last - first + 1;
            format_default_fold_text(core::slice::from_raw_parts_mut(buf, 51), count);
            result = buf;
        }
        result
    }
}
pub(super) fn builtin(result: *mut Value) {
    // SAFETY: Caller guarantees `result` is writable and `curbuf` and fold v: variables are valid.
    unsafe {
        (*result).set_payload(TypedPayload::Text(ptr::null_mut()));
        let first = retired::reovim_fold_native_text_number(retired::VV_FOLDSTART) as i32;
        let last = retired::reovim_fold_native_text_number(retired::VV_FOLDEND) as i32;
        let dashes = retired::reovim_fold_native_text_string(retired::VV_FOLDDASHES);
        if first > 0
            && reovim_base::live_state::current_buffer().is_some_and(|buf| last <= buf.line_count())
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
            let dashes_slice = if dashes.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(dashes, garray::string_len(dashes))
            };
            let (mut built, prefix) = build_builtin_fold_text(dashes_slice, count, text_slice);
            cleanup(&mut built[prefix..]);
            let len = built.iter().position(|&b| b == 0).unwrap_or(built.len());
            (*result).set_bytes(&built[..len]);
        }
    }
}
pub(super) fn builtin_result(args: *mut Value, result: *mut Value) {
    // SAFETY: Caller guarantees `args` and `result` are live Vimscript `typval_T` pointers on the main thread.
    unsafe {
        (*result).set_payload(TypedPayload::Text(ptr::null_mut()));
        let Some(_entered_guard) = retired::FoldTextEnteredGuard::try_enter() else {
            return;
        };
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
                    let concatenated = reovim_base::text::concat_str_cstr(text, chunk);
                    reovim_base::array_host::free(text.cast());
                    text = concatenated;
                }
            }
            crate::upcalls_l4_display::reovim_upcall_l4d_decor_clear_virttext(&mut vt);
            (*result).set_owned_string(text);
        }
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

    #[test]
    fn sanitize_and_format_fold_text_helpers() {
        let mut s = b"a\tb\tc\0".to_vec();
        let hit = sanitize_fold_text_in_place(&mut s, |_| 1, |_| true, |b| b[0] < b' ');
        assert!(!hit && s == b"a b c\0");
        let mut c = b"a\t\x01b\0".to_vec();
        let hit = sanitize_fold_text_in_place(&mut c, |_| 1, |_| true, |b| b[0] < b' ');
        assert!(hit && c == b"a \x01b\0");

        let mut buf = [0u8; 51];
        format_default_fold_text(&mut buf, 1);
        assert_eq!(&buf[..19], b"+--  1 line folded\0");
        format_default_fold_text(&mut buf, 42);
        assert_eq!(&buf[..21], b"+-- 42 lines folded \0");

        let (one, p1) = build_builtin_fold_text(b"--", 1, b"fn()");
        assert_eq!(one, b"+---  1 line: fn()\0");
        assert_eq!(p1, 14);
        let (many, p2) = build_builtin_fold_text(b"-", 12, b"x");
        assert_eq!(many, b"+-- 12 lines: x\0");
        assert_eq!(p2, 14);
    }
}
