//! Native user-command attribute parsing, including original failure side effects.
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::message::FormatArg;
use std::ffi::CString;

pub struct AddressName {
    pub kind: i32,
    pub name: &'static CStr,
    pub short_name: &'static CStr,
}

/// The names of the kind of address that a user command has; those that count lines have none.
pub(super) fn address_name(address: i32) -> Option<&'static AddressName> {
    retired::addr_type_complete.iter().find(|candidate| {
        candidate.kind != retired::ATTRIBUTE_CONTEXTS[1] && candidate.kind == address
    })
}

/// The attributes of `:command` before the name. What an attribute sets before a later one is
/// refused is dropped with them.
pub(super) struct Attributes {
    pub flags: u32,
    pub default: i32,
    pub buffer: bool,
    pub completion: i32,
    pub completion_argument: Option<CString>,
    pub address: i32,
}

/// What a `-complete=` value means.
pub struct Completion {
    pub kind: i32,
    /// The `EX_*` flags that it adds to the command.
    pub flags: u32,
    /// The function of `custom` and `customlist`.
    pub argument: Option<CString>,
}

pub(super) fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// `text` from its first byte that is no space or tab.
pub(super) fn skip_blanks(text: &[u8]) -> &[u8] {
    let blanks = text.iter().take_while(|&&byte| is_blank(byte)).count();
    &text[blanks..]
}

/// The length of the word that `text` starts with.
pub(super) fn word_length(text: &[u8]) -> usize {
    text.iter().take_while(|&&byte| !is_blank(byte)).count()
}

/// Splits a `-complete=` argument at the first comma into `(name, extra)`.
pub(crate) fn split_compl_arg(value: &[u8]) -> (&[u8], Option<&[u8]>) {
    match value.iter().position(|&b| b == b',') {
        Some(idx) => (&value[..idx], Some(&value[idx + 1..])),
        None => (value, None),
    }
}

/// Splits a user-command attribute at the first `=` into `(name, value)`.
pub(crate) fn split_attr_kv(attr: &[u8]) -> (&[u8], Option<&[u8]>) {
    match attr.iter().position(|&b| b == b'=') {
        Some(idx) => (&attr[..idx], Some(&attr[idx + 1..])),
        None => (attr, None),
    }
}

/// Case-insensitive ASCII prefix match matching C `strncasecmp(input, keyword, input.len()) == 0`.
pub(crate) fn ascii_prefix_eq_ignore_case(input: &[u8], keyword: &[u8]) -> bool {
    input.len() <= keyword.len() && keyword[..input.len()].eq_ignore_ascii_case(input)
}

/// Classifies a valueless user-command attribute (`bang`, `buffer`, `register`, `keepscript`, `bar`).
pub(crate) fn classify_simple_attr(attr: &[u8]) -> Option<usize> {
    const SIMPLE: [&[u8]; 5] = [b"bang", b"buffer", b"register", b"keepscript", b"bar"];
    SIMPLE
        .iter()
        .position(|&name| ascii_prefix_eq_ignore_case(attr, name))
}

/// Maps a `-nargs=` value (`0`, `1`, `*`, `?`, `+`) to its `EX_*` flag bitmask.
pub(crate) fn parse_nargs_flags(value: &[u8], masks: &[u32; 13]) -> Option<u32> {
    match value {
        b"0" => Some(0),
        b"1" => Some(masks[4] | masks[5] | masks[6]),
        b"*" => Some(masks[4]),
        b"?" => Some(masks[4] | masks[5]),
        b"+" => Some(masks[4] | masks[6]),
        _ => None,
    }
}

fn fail<T>(error: i32, text: FormatArg<'_>) -> Option<T> {
    retired::reovim_usercmd_native_attribute_error(error, text);
    None
}

/// The kind of address that `value` names, `None` after an error message.
pub fn parse_addr_type(value: &[u8]) -> Option<i32> {
    if let Some(entry) = retired::addr_type_complete
        .iter()
        .find(|entry| entry.name.to_bytes() == value)
    {
        return Some(entry.kind);
    }
    fail(0, FormatArg::Bytes(&value[..word_length(value)]))
}

/// Parses the `-complete=` value in the first `length` bytes of `text`, `None` after an error
/// message, which shows all of `text`.
pub fn parse_completion(text: &[u8], length: usize) -> Option<Completion> {
    let (head, extra) = split_compl_arg(&text[..length]);
    let kind = super::user::completion_kind(head);
    let Some(kind) = kind else {
        return fail(1, FormatArg::Bytes(text));
    };
    let custom = kind == retired::EXPAND_USER_DEFINED || kind == retired::EXPAND_USER_LIST;
    if !custom && extra.is_some() {
        return fail(2, FormatArg::Null);
    }
    if custom && extra.is_none() {
        return fail(3, FormatArg::Null);
    }
    let flags = if kind == retired::ATTRIBUTE_CONTEXTS[3] {
        retired::ATTRIBUTE_MASKS[11]
    } else if retired::ATTRIBUTE_CONTEXTS[4..].contains(&kind) {
        retired::ATTRIBUTE_MASKS[12]
    } else {
        0
    };
    Some(Completion {
        kind,
        flags,
        argument: extra.map(super::registry::c_string),
    })
}

impl Attributes {
    /// Takes the attribute in the first `length` bytes of `text`, the line after its `-`. `None`
    /// after an error message.
    pub(super) fn scan(&mut self, text: &[u8], length: usize) -> Option<()> {
        if length == 0 {
            return fail(4, FormatArg::Null);
        }
        let attr = &text[..length];
        if let Some(index) = classify_simple_attr(attr) {
            match index {
                0 => self.flags |= retired::ATTRIBUTE_MASKS[0],
                1 => self.buffer = true,
                2 => self.flags |= retired::ATTRIBUTE_MASKS[1],
                3 => self.flags |= retired::ATTRIBUTE_MASKS[2],
                _ => self.flags |= retired::ATTRIBUTE_MASKS[3],
            }
            return Some(());
        }
        let (name, value) = split_attr_kv(attr);
        if ascii_prefix_eq_ignore_case(name, b"nargs") {
            let Some(mask) =
                value.and_then(|value| parse_nargs_flags(value, &retired::ATTRIBUTE_MASKS))
            else {
                return fail(5, FormatArg::Null);
            };
            self.flags |= mask;
        } else if ascii_prefix_eq_ignore_case(name, b"range") {
            self.flags |= retired::ATTRIBUTE_MASKS[7];
            if value == Some(b"%") {
                self.flags |= retired::ATTRIBUTE_MASKS[8];
            } else if let Some(value) = value {
                self.count(value)?;
                self.flags |= retired::ATTRIBUTE_MASKS[9];
                if value.is_empty() {
                    return fail(7, FormatArg::Null);
                }
            }
            if self.address == retired::ATTRIBUTE_CONTEXTS[0] {
                self.address = retired::ATTRIBUTE_CONTEXTS[1];
            }
        } else if ascii_prefix_eq_ignore_case(name, b"count") {
            self.flags |= retired::ATTRIBUTE_MASKS[10]
                | retired::ATTRIBUTE_MASKS[9]
                | retired::ATTRIBUTE_MASKS[7];
            if self.address == retired::ATTRIBUTE_CONTEXTS[0] {
                self.address = retired::ATTRIBUTE_CONTEXTS[2];
            }
            if let Some(value) = value {
                self.count(value)?;
            }
            self.default = self.default.max(0);
        } else if ascii_prefix_eq_ignore_case(name, b"complete") {
            let Some(value) = value else {
                return fail(8, FormatArg::Str(c"-complete"));
            };
            let parsed = parse_completion(&text[name.len() + 1..], value.len())?;
            self.completion = parsed.kind;
            self.flags |= parsed.flags;
            if parsed.argument.is_some() {
                self.completion_argument = parsed.argument;
            }
        } else if ascii_prefix_eq_ignore_case(name, b"addr") {
            self.flags |= retired::ATTRIBUTE_MASKS[7];
            let Some(value) = value else {
                return fail(8, FormatArg::Str(c"-addr"));
            };
            self.address = parse_addr_type(value)?;
            if self.address != retired::ATTRIBUTE_CONTEXTS[1] {
                self.flags |= retired::ATTRIBUTE_MASKS[9];
            }
        } else {
            return fail(9, FormatArg::Bytes(attr));
        }
        Some(())
    }

    /// The default count in `value`, all of which has to be a number.
    fn count(&mut self, value: &[u8]) -> Option<()> {
        if self.default >= 0 {
            return fail(6, FormatArg::Null);
        }
        let (count, consumed) = reovim_base::text::getdigits_i32_bytes(value, true, 0);
        self.default = count;
        if consumed != value.len() {
            return fail(7, FormatArg::Null);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_compl_arg_handles_comma_and_plain() {
        assert_eq!(split_compl_arg(b"file"), (b"file".as_slice(), None));
        assert_eq!(
            split_compl_arg(b"custom,MyFunc"),
            (b"custom".as_slice(), Some(b"MyFunc".as_slice()))
        );
        assert_eq!(
            split_compl_arg(b"customlist,v:lua.foo,bar"),
            (b"customlist".as_slice(), Some(b"v:lua.foo,bar".as_slice()))
        );
        assert_eq!(
            split_compl_arg(b"custom,"),
            (b"custom".as_slice(), Some(b"".as_slice()))
        );
        assert_eq!(split_compl_arg(b""), (b"".as_slice(), None));
    }

    #[test]
    fn split_attr_kv_handles_equals_and_bare() {
        assert_eq!(split_attr_kv(b"bang"), (b"bang".as_slice(), None));
        assert_eq!(
            split_attr_kv(b"nargs=+"),
            (b"nargs".as_slice(), Some(b"+".as_slice()))
        );
        assert_eq!(
            split_attr_kv(b"range="),
            (b"range".as_slice(), Some(b"".as_slice()))
        );
        assert_eq!(
            split_attr_kv(b"a=b=c"),
            (b"a".as_slice(), Some(b"b=c".as_slice()))
        );
    }

    #[test]
    fn classify_simple_attr_matches_case_insensitive_prefixes() {
        assert_eq!(classify_simple_attr(b"bang"), Some(0));
        assert_eq!(classify_simple_attr(b"BAN"), Some(0));
        assert_eq!(classify_simple_attr(b"buffer"), Some(1));
        assert_eq!(classify_simple_attr(b"buf"), Some(1));
        assert_eq!(classify_simple_attr(b"register"), Some(2));
        assert_eq!(classify_simple_attr(b"keepscript"), Some(3));
        assert_eq!(classify_simple_attr(b"bar"), Some(4));
        assert_eq!(classify_simple_attr(b"bangs"), None);
        assert_eq!(classify_simple_attr(b"nargs"), None);
    }

    #[test]
    fn parse_nargs_flags_maps_all_valid_and_rejects_invalid() {
        let m = retired::ATTRIBUTE_MASKS;
        assert_eq!(parse_nargs_flags(b"0", &m), Some(0));
        assert_eq!(parse_nargs_flags(b"1", &m), Some(m[4] | m[5] | m[6]));
        assert_eq!(parse_nargs_flags(b"*", &m), Some(m[4]));
        assert_eq!(parse_nargs_flags(b"?", &m), Some(m[4] | m[5]));
        assert_eq!(parse_nargs_flags(b"+", &m), Some(m[4] | m[6]));
        assert_eq!(parse_nargs_flags(b"", &m), None);
        assert_eq!(parse_nargs_flags(b"2", &m), None);
        assert_eq!(parse_nargs_flags(b"10", &m), None);
    }
}
