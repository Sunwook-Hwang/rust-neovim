//! Tag results become completion strings or dictionaries under one Rust owner.
use super::Pointers;
use crate::value::{self, Dict, List};
use core::{ffi::c_void, mem::MaybeUninit, ptr};

fn has_bounded_c_prefix(haystack: &[u8], needle: &[u8], n: usize) -> bool {
    let h = &haystack[..haystack.len().min(n)];
    let p = &needle[..needle.len().min(n)];
    h == p
}

fn tag_expand_flags(names: bool, has_slash: bool) -> i32 {
    4 | 32 | 256 | if names { 2 } else { 0 } | if has_slash { 0 } else { 8 }
}

fn trim_trailing_crlf(mut bytes: &[u8]) -> &[u8] {
    while let Some(&b) = bytes.last() {
        if matches!(b, b'\r' | b'\n') {
            bytes = &bytes[..bytes.len() - 1];
        } else {
            break;
        }
    }
    bytes
}

#[derive(Debug, PartialEq, Eq)]
struct TagExtensionField<'a> {
    key: &'a [u8],
    value: &'a [u8],
}

fn parse_extension_fields<'a>(
    tail: &'a [u8],
    kind_span: Option<(usize, usize)>,
    char_len: impl Fn(&[u8]) -> usize,
) -> Vec<TagExtensionField<'a>> {
    let mut fields = Vec::new();
    let mut i = 0;
    while i < tail.len() && !matches!(tail[i], b'\n' | b'\r') {
        if let Some((ks, ke)) = kind_span
            && (i == ks || (i + 5 == ks && tail[i..].starts_with(b"kind:")))
        {
            i = ke.saturating_sub(1);
        } else if tail[i..].starts_with(b"file:") {
            i += 4;
        } else if !matches!(tail[i], b' ' | b'\t') {
            let key_start = i;
            while i < tail.len() && (b' '..127).contains(&tail[i]) && tail[i] != b':' {
                i += 1;
            }
            let key_len = i - key_start;
            if i < tail.len() && tail[i] == b':' && key_len > 0 {
                i += 1;
                let val_start = i;
                while i < tail.len() && tail[i] >= b' ' {
                    i += 1;
                }
                fields.push(TagExtensionField {
                    key: &tail[key_start..key_start + key_len],
                    value: &tail[val_start..i],
                });
            } else {
                while i < tail.len() && tail[i] >= b' ' {
                    i += 1;
                }
            }
            if i >= tail.len() {
                break;
            }
        }
        i += char_len(&tail[i..]).max(1);
    }
    fields
}

/// Pure Safe Rust formatter for `"Duplicate field name: <field>\0"` into a bounded buffer.
fn format_duplicate_field(dst: &mut [u8], field: Option<&[u8]>) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    for part in [
        b"Duplicate field name: ".as_slice(),
        field.unwrap_or(b"[NULL]"),
    ] {
        let take = part.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&part[..take]);
        pos += take;
    }
    dst[pos] = 0;
    pos
}

/// Pure Safe Rust builder for `<name>\0<kind>\0` prefix used by `reovim_tag_expand`.
fn build_expanded_tag_prefix(name: &[u8], kind: Option<u8>, out: &mut Vec<u8>) {
    out.clear();
    out.reserve(name.len() + 3);
    out.extend_from_slice(name);
    out.push(0);
    out.push(kind.filter(|&b| b != 0).unwrap_or(b'f'));
    out.push(0);
}

unsafe fn duplicate(field: *const u8) {
    // SAFETY: Caller guarantees `field` is null or NUL-terminated and message IO buffer is valid.
    unsafe {
        crate::message::reovim_verbose_enter();
        let cap = crate::message::host::io_capacity();
        if cap > 0 {
            let dst = core::slice::from_raw_parts_mut(crate::message::host::io_buffer(), cap);
            let field_bytes =
                (!field.is_null()).then(|| core::ffi::CStr::from_ptr(field.cast()).to_bytes());
            format_duplicate_field(dst, field_bytes);
        }
        crate::message::reovim_smsg(0);
        crate::message::reovim_verbose_leave();
    }
}
#[inline]
pub(super) unsafe fn prefix(p: *const u8, s: *const u8, n: usize) -> bool {
    // SAFETY: Caller guarantees `p` and `s` are valid NUL-terminated strings.
    unsafe {
        let p_bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        let s_bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
        has_bounded_c_prefix(p_bytes, s_bytes, n)
    }
}
pub(crate) unsafe fn reovim_tag_expand(
    names: bool,
    pat: *mut u8,
    count: *mut i32,
    output: *mut *mut *mut u8,
    frame: *mut c_void,
) -> i32 {
    // SAFETY: Caller guarantees `pat`, `count`, `output`, `frame`, and `curbuf` are valid.
    unsafe {
        let slash = *pat == b'/';
        let flags = tag_expand_flags(names, slash);
        let filename = *(*super::retired::curbuf_ptr())
            .cast::<u8>()
            .add(super::enumerate::BUFFER_FILENAME)
            .cast::<*mut u8>();
        let result = super::search::reovim_tag_find(
            if slash { pat.add(1) } else { pat },
            count,
            output,
            flags,
            300,
            filename,
            frame,
        );
        if result == 1 && !names {
            let mut scratch = Vec::with_capacity(100);
            for i in 0..*count {
                let mut tag = MaybeUninit::<Pointers>::uninit();
                let t = tag.as_mut_ptr();
                let record = *(*output).add(i as usize);
                super::parse_match(record, t);
                let name_len = (*t).name_end.offset_from((*t).name) as usize;
                let name_bytes = core::slice::from_raw_parts((*t).name, name_len);
                let kind_byte = (!(*t).kind.is_null()).then(|| *(*t).kind);
                build_expanded_tag_prefix(name_bytes, kind_byte, &mut scratch);
                let prefix_len = scratch.len();
                let filename_len = (*t).filename_end.offset_from((*t).filename) as usize;
                ptr::copy((*t).filename, record.add(prefix_len), filename_len);
                *record.add(prefix_len + filename_len) = 0;
                ptr::copy_nonoverlapping(scratch.as_ptr(), record, prefix_len);
            }
        }
        result
    }
}
unsafe fn field(d: *mut Dict, key: *const u8, start: *const u8, end: *const u8) -> i32 {
    // SAFETY: Caller guarantees `d` is valid, `key` is NUL-terminated, and `start..end` is readable.
    unsafe {
        if !value::reovim_tv_dict_find(d, key, -1).is_null() {
            if *super::retired::p_verbose_ptr() > 0 {
                duplicate(key);
            }
            return 0;
        }
        let mut buf = Vec::new();
        if !start.is_null() {
            let slice = if end.is_null() {
                trim_trailing_crlf(core::slice::from_raw_parts(
                    start,
                    crate::text::length(start),
                ))
            } else {
                core::slice::from_raw_parts(start, end.offset_from(start) as usize)
            };
            let len = slice.len().min(super::files::MAX_PATH - 1);
            buf.reserve_exact(len + 1);
            buf.extend_from_slice(&slice[..len]);
        }
        buf.push(0);
        value::reovim_tv_dict_add_str_len(d, key, crate::text::length(key), buf.as_ptr(), -1)
    }
}
pub(crate) unsafe fn reovim_tag_get_results(
    list: *mut List,
    pat: *mut u8,
    filename: *mut u8,
    frame: *mut c_void,
) -> i32 {
    // SAFETY: Caller guarantees `list`, `pat`, `filename`, and `frame` follow tag search contracts.
    unsafe {
        let mut count = MaybeUninit::<i32>::uninit();
        let mut matches = MaybeUninit::<*mut *mut u8>::uninit();
        let mut result = super::search::reovim_tag_find(
            pat,
            count.as_mut_ptr(),
            matches.as_mut_ptr(),
            4 | 8,
            i32::MAX,
            filename,
            frame,
        );
        let count = count.assume_init();
        let matches = matches.assume_init();
        if result != 1 || count <= 0 {
            return result;
        }
        let mut tag = MaybeUninit::<Pointers>::uninit();
        let t = tag.as_mut_ptr();
        for i in 0..count {
            let record = *matches.add(i as usize);
            if super::parse_match(record, t) == 0 {
                crate::regex::free(record.cast());
                continue;
            }
            let static_tag = super::static_tag(t);
            if core::ffi::CStr::from_ptr((*t).name.cast())
                .to_bytes()
                .starts_with(b"!_TAG_")
            {
                crate::regex::free(record.cast());
                continue;
            }
            let d = value::reovim_tv_dict_alloc();
            value::reovim_tv_list_append_dict(list, d);
            let full = super::files::reovim_tag_full_filename(t, frame);
            if field(d, c"name".as_ptr().cast(), (*t).name, (*t).name_end) == 0
                || field(d, c"filename".as_ptr().cast(), full, ptr::null()) == 0
                || field(d, c"cmd".as_ptr().cast(), (*t).command, (*t).command_end) == 0
                || field(
                    d,
                    c"kind".as_ptr().cast(),
                    (*t).kind,
                    if (*t).kind.is_null() {
                        ptr::null()
                    } else {
                        (*t).kind_end
                    },
                ) == 0
                || value::reovim_tv_dict_add_nr(
                    d,
                    c"static".as_ptr().cast(),
                    6,
                    i64::from(static_tag),
                ) == 0
            {
                result = 0;
            }
            crate::regex::free(full.cast());
            if !(*t).command_end.is_null() {
                let tail_ptr = (*t).command_end.add(3);
                let tail_len = crate::text::length(tail_ptr);
                let tail = core::slice::from_raw_parts(tail_ptr, tail_len);
                let kind_span = if !(*t).kind.is_null()
                    && (*t).kind >= tail_ptr
                    && (*t).kind_end >= (*t).kind
                {
                    let ks = (*t).kind.offset_from(tail_ptr) as usize;
                    let ke = (*t).kind_end.offset_from(tail_ptr) as usize;
                    Some((ks, ke))
                } else {
                    None
                };
                let ext_fields = parse_extension_fields(tail, kind_span, |slice| {
                    crate::utf8::reovim_utf_ptr2len(slice.as_ptr()) as usize
                });
                let mut key_buf = Vec::new();
                for ext in ext_fields {
                    key_buf.clear();
                    key_buf.extend_from_slice(ext.key);
                    key_buf.push(0);
                    let val_start = ext.value.as_ptr();
                    let val_end = val_start.add(ext.value.len());
                    if field(d, key_buf.as_ptr(), val_start, val_end) == 0 {
                        result = 0;
                    }
                }
            }
            crate::regex::free(record.cast());
        }
        crate::regex::free(matches.cast());
        result
    }
}
pub(crate) unsafe fn reovim_tag_length_advance(length: i32) {
    // SAFETY: Caller guarantees the message output subsystem is initialized.
    unsafe {
        if length == i32::MAX {
            crate::message::reovim_msg_putchar(i32::from(b'\n'));
            crate::message::reovim_msg_advance(24);
        } else {
            crate::message::reovim_msg_advance(length.wrapping_add(13));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_bounded_c_prefix_matches_strncmp_semantics() {
        assert!(has_bounded_c_prefix(b"file:foo", b"file:", 5));
        assert!(!has_bounded_c_prefix(b"fil", b"file:", 5));
        assert!(has_bounded_c_prefix(b"fil", b"fil", 5));
        assert!(has_bounded_c_prefix(b"kind:f", b"kind:", 5));
    }

    #[test]
    fn tag_expand_flags_sets_expected_bitmask() {
        assert_eq!(tag_expand_flags(false, false), 4 | 32 | 256 | 8);
        assert_eq!(tag_expand_flags(true, false), 4 | 32 | 256 | 2 | 8);
        assert_eq!(tag_expand_flags(false, true), 4 | 32 | 256);
        assert_eq!(tag_expand_flags(true, true), 4 | 32 | 256 | 2);
    }

    #[test]
    fn trim_trailing_crlf_strips_cr_and_lf_only() {
        assert_eq!(trim_trailing_crlf(b"hello\r\n\n"), b"hello");
        assert_eq!(trim_trailing_crlf(b"hello  "), b"hello  ");
        assert_eq!(trim_trailing_crlf(b"\r\n"), b"");
    }

    #[test]
    fn parse_extension_fields_extracts_key_values_and_skips_kind_and_file() {
        let tail = b"kind:f\tfile:\tlanguage:Rust\tline:42\r\n";
        let fields = parse_extension_fields(tail, Some((5, 6)), |_| 1);
        assert_eq!(
            fields,
            vec![
                TagExtensionField {
                    key: b"language",
                    value: b"Rust",
                },
                TagExtensionField {
                    key: b"line",
                    value: b"42",
                },
            ]
        );
    }

    #[test]
    fn format_duplicate_field_and_expanded_tag_prefix_handle_edge_cases() {
        let mut buf = [0xffu8; 40];
        let n = format_duplicate_field(&mut buf, Some(b"kind"));
        assert_eq!(&buf[..n + 1], b"Duplicate field name: kind\0");
        let n = format_duplicate_field(&mut buf, None);
        assert_eq!(&buf[..n + 1], b"Duplicate field name: [NULL]\0");

        let mut prefix = Vec::new();
        build_expanded_tag_prefix(b"my_fn", Some(b'v'), &mut prefix);
        assert_eq!(prefix, b"my_fn\0v\0");
        build_expanded_tag_prefix(b"my_fn", None, &mut prefix);
        assert_eq!(prefix, b"my_fn\0f\0");
        build_expanded_tag_prefix(b"my_fn", Some(0), &mut prefix);
        assert_eq!(prefix, b"my_fn\0f\0");
    }
}
