//! Tag results become completion strings or dictionaries under one Rust owner.
use super::{TagLine, search::Search};
use crate::value::owned::OwnedDict;
use crate::value::{Dict, List};
use core::ffi::CStr;
use reovim_base::found_names::FoundNames;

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

/// Writes what the list of tags shows of one tag: its name, kind and file with a NUL between them.
fn push_listed_tag(name: &[u8], kind: Option<u8>, file: &[u8], text: &mut Vec<u8>) {
    let kind = [0, kind.filter(|&byte| byte != 0).unwrap_or(b'f'), 0];
    for part in [name, &kind, file] {
        text.extend_from_slice(part);
    }
}

fn duplicate(field: Option<&[u8]>) {
    crate::message::reovim_verbose_enter();
    let cap = crate::message::host::io_capacity();
    let mut dst = vec![0u8; cap];
    let n = format_duplicate_field(&mut dst, field);
    crate::message::smsg_bytes(0, &dst[..n]);
    crate::message::reovim_verbose_leave();
}
/// The tags that `pattern` matches; the kind and the file of each too, unless only `names`.
pub(crate) fn expand_tags(names: bool, pattern: &CStr) -> Option<FoundNames> {
    let slash = pattern.to_bytes().starts_with(b"/");
    let subject = if slash { &pattern[1..] } else { pattern };
    let filename = super::current_file();
    let found = super::search::find(&Search {
        pattern: subject,
        flags: tag_expand_flags(names, slash),
        minimum: super::search::MANY,
        filename: filename.as_deref(),
    })?;
    if names {
        return Some(found.into_names());
    }
    let mut shown = FoundNames::with_room(found.len());
    for tag in found.iter().filter_map(|found| TagLine::parse(found.line)) {
        let kind = tag.kind().map(|kind| kind.first().copied().unwrap_or(0));
        shown.push_with(|text| push_listed_tag(tag.name(), kind, tag.filename(), text));
    }
    Some(shown)
}

/// The names of the tags that the pattern of a completion in Insert mode matches.
pub(crate) fn complete_tags(pattern: &CStr, flags: i32, minimum: i32) -> Option<FoundNames> {
    let filename = super::current_file();
    let found = super::search::find(&Search {
        pattern,
        flags,
        minimum,
        filename: filename.as_deref(),
    })?;
    Some(found.into_names())
}

/// Adds a field unless there is one of that name. A part without an end of its own goes to the end
/// of the line, which is not a part of it.
fn field(d: &mut Dict, key: &[u8], text: &[u8]) {
    if d.find_item(key).is_some() {
        if reovim_base::option_values::VERBOSE.get() > 0 {
            duplicate(Some(key));
        }
        return;
    }
    d.add_bytes(key, &text[..text.len().min(super::files::MAX_PATH - 1)]);
}

/// Adds a dictionary to `list` for each tag that `pattern` matches.
pub(crate) fn reovim_tag_get_results(list: &mut List, pattern: &CStr, filename: Option<&CStr>) {
    let Some(found) = super::search::find(&Search {
        pattern,
        flags: 4 | 8,
        minimum: i32::MAX,
        filename,
    }) else {
        return;
    };
    for found in found.iter() {
        let Some(tag) = TagLine::parse(found.line) else {
            continue;
        };
        if tag.name().starts_with(b"!_TAG_") {
            continue;
        }
        let full = super::files::full_filename(&tag, found.tags_file);
        let mut d = OwnedDict::new();
        field(&mut d, b"name", tag.name());
        field(&mut d, b"filename", trim_trailing_crlf(full.to_bytes()));
        field(
            &mut d,
            b"cmd",
            tag.command()
                .unwrap_or_else(|| trim_trailing_crlf(tag.command_and_rest())),
        );
        field(&mut d, b"kind", tag.kind().unwrap_or_default());
        d.add_number(b"static", i64::from(tag.is_static()));
        if let Some(start) = tag.fields_start() {
            let kind = tag.kind.as_ref();
            let kind = kind.map(|kind| (kind.start - start, kind.end - start));
            let tail = &found.line.to_bytes()[start..];
            for extra in parse_extension_fields(tail, kind, reovim_base::utf8::byte_length_slice) {
                field(&mut d, extra.key, extra.value);
            }
        }
        list.append_dict(d);
    }
}
pub(crate) fn reovim_tag_length_advance(length: i32) {
    if length == i32::MAX {
        crate::message::reovim_msg_putchar(i32::from(b'\n'));
        crate::message::reovim_msg_advance(24);
    } else {
        crate::message::reovim_msg_advance(length.wrapping_add(13));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_duplicate_field_is_named() {
        let mut buf = [0xffu8; 40];
        let n = format_duplicate_field(&mut buf, Some(b"kind"));
        assert_eq!(&buf[..n + 1], b"Duplicate field name: kind\0");
        let n = format_duplicate_field(&mut buf, None);
        assert_eq!(&buf[..n + 1], b"Duplicate field name: [NULL]\0");
    }

    #[test]
    fn a_listed_tag_has_its_kind_and_file_after_it() {
        let mut found = FoundNames::default();
        for kind in [Some(b'v'), None, Some(0)] {
            found.push_with(|text| push_listed_tag(b"my_fn", kind, b"a.c", text));
        }
        assert_eq!(
            found.iter().collect::<Vec<_>>(),
            [&b"my_fn\0v\0a.c"[..], b"my_fn\0f\0a.c", b"my_fn\0f\0a.c"]
        );
    }
}
