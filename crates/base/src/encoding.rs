//! The names of encodings: `enc_canon_table`, `enc_alias_table` and what mbyte.c does with them.
use crate::{editor_globals::FENC_DEFAULT, text_unicode::encoding_skip_len};
use std::ffi::{CStr, CString};

struct Encoding {
    name: &'static CStr,
    props: i32,
}

struct Alias {
    name: &'static CStr,
    canonical: usize,
}

pub const ENC_8BIT: i32 = 1;
pub const ENC_DBCS: i32 = 2;
pub const ENC_UNICODE: i32 = 4;
pub const ENC_ENDIAN_B: i32 = 16;
pub const ENC_ENDIAN_L: i32 = 32;
pub const ENC_2BYTE: i32 = 64;
pub const ENC_4BYTE: i32 = 128;
pub const ENC_2WORD: i32 = 256;
pub const ENC_LATIN1: i32 = 512;
pub const ENC_LATIN9: i32 = 1024;
pub const ENC_MACROMAN: i32 = 2048;

const DBCS_DEBUG: i32 = -1;
const DBCS_JPN: i32 = 932;
const DBCS_JPNU: i32 = 9932;
const DBCS_KOR: i32 = 949;
const DBCS_KORU: i32 = 9949;
const DBCS_CHS: i32 = 936;
const DBCS_CHSU: i32 = 9936;
const DBCS_CHT: i32 = 950;
const DBCS_CHTU: i32 = 9950;

const IDX_LATIN_1: usize = 0;
const IDX_ISO_2: usize = 1;
const IDX_ISO_3: usize = 2;
const IDX_ISO_4: usize = 3;
const IDX_ISO_5: usize = 4;
const IDX_ISO_6: usize = 5;
const IDX_ISO_7: usize = 6;
const IDX_ISO_8: usize = 7;
const IDX_ISO_9: usize = 8;
const IDX_ISO_10: usize = 9;
const IDX_ISO_11: usize = 10;
const IDX_ISO_13: usize = 11;
const IDX_ISO_14: usize = 12;
const IDX_ISO_15: usize = 13;
const IDX_UTF8: usize = 16;
const IDX_UCS2: usize = 17;
const IDX_UCS2LE: usize = 18;
const IDX_UTF16: usize = 19;
const IDX_UTF16LE: usize = 20;
const IDX_UCS4: usize = 21;
const IDX_UCS4LE: usize = 22;
const IDX_EUC_JP: usize = 24;
const IDX_SJIS: usize = 25;
const IDX_EUC_KR: usize = 26;
const IDX_EUC_CN: usize = 27;
const IDX_EUC_TW: usize = 28;
const IDX_BIG5: usize = 29;
const IDX_CP932: usize = 45;
const IDX_CP936: usize = 46;
const IDX_CP949: usize = 47;
const IDX_CP950: usize = 48;
const IDX_MACROMAN: usize = 57;

const fn enc(name: &'static CStr, props: i32, _codepage: i32) -> Encoding {
    Encoding { name, props }
}

const fn alias(name: &'static CStr, canonical: usize) -> Alias {
    Alias { name, canonical }
}

static ENC_CANON_TABLE: [Encoding; 59] = [
    enc(c"latin1", ENC_8BIT + ENC_LATIN1, 1252),
    enc(c"iso-8859-2", ENC_8BIT, 0),
    enc(c"iso-8859-3", ENC_8BIT, 0),
    enc(c"iso-8859-4", ENC_8BIT, 0),
    enc(c"iso-8859-5", ENC_8BIT, 0),
    enc(c"iso-8859-6", ENC_8BIT, 0),
    enc(c"iso-8859-7", ENC_8BIT, 0),
    enc(c"iso-8859-8", ENC_8BIT, 0),
    enc(c"iso-8859-9", ENC_8BIT, 0),
    enc(c"iso-8859-10", ENC_8BIT, 0),
    enc(c"iso-8859-11", ENC_8BIT, 0),
    enc(c"iso-8859-13", ENC_8BIT, 0),
    enc(c"iso-8859-14", ENC_8BIT, 0),
    enc(c"iso-8859-15", ENC_8BIT + ENC_LATIN9, 0),
    enc(c"koi8-r", ENC_8BIT, 0),
    enc(c"koi8-u", ENC_8BIT, 0),
    enc(c"utf-8", ENC_UNICODE, 0),
    enc(c"ucs-2", ENC_UNICODE + ENC_ENDIAN_B + ENC_2BYTE, 0),
    enc(c"ucs-2le", ENC_UNICODE + ENC_ENDIAN_L + ENC_2BYTE, 0),
    enc(c"utf-16", ENC_UNICODE + ENC_ENDIAN_B + ENC_2WORD, 0),
    enc(c"utf-16le", ENC_UNICODE + ENC_ENDIAN_L + ENC_2WORD, 0),
    enc(c"ucs-4", ENC_UNICODE + ENC_ENDIAN_B + ENC_4BYTE, 0),
    enc(c"ucs-4le", ENC_UNICODE + ENC_ENDIAN_L + ENC_4BYTE, 0),
    enc(c"debug", ENC_DBCS, DBCS_DEBUG),
    enc(c"euc-jp", ENC_DBCS, DBCS_JPNU),
    enc(c"sjis", ENC_DBCS, DBCS_JPN),
    enc(c"euc-kr", ENC_DBCS, DBCS_KORU),
    enc(c"euc-cn", ENC_DBCS, DBCS_CHSU),
    enc(c"euc-tw", ENC_DBCS, DBCS_CHTU),
    enc(c"big5", ENC_DBCS, DBCS_CHT),
    enc(c"cp437", ENC_8BIT, 437),
    enc(c"cp737", ENC_8BIT, 737),
    enc(c"cp775", ENC_8BIT, 775),
    enc(c"cp850", ENC_8BIT, 850),
    enc(c"cp852", ENC_8BIT, 852),
    enc(c"cp855", ENC_8BIT, 855),
    enc(c"cp857", ENC_8BIT, 857),
    enc(c"cp860", ENC_8BIT, 860),
    enc(c"cp861", ENC_8BIT, 861),
    enc(c"cp862", ENC_8BIT, 862),
    enc(c"cp863", ENC_8BIT, 863),
    enc(c"cp865", ENC_8BIT, 865),
    enc(c"cp866", ENC_8BIT, 866),
    enc(c"cp869", ENC_8BIT, 869),
    enc(c"cp874", ENC_8BIT, 874),
    enc(c"cp932", ENC_DBCS, DBCS_JPN),
    enc(c"cp936", ENC_DBCS, DBCS_CHS),
    enc(c"cp949", ENC_DBCS, DBCS_KOR),
    enc(c"cp950", ENC_DBCS, DBCS_CHT),
    enc(c"cp1250", ENC_8BIT, 1250),
    enc(c"cp1251", ENC_8BIT, 1251),
    enc(c"cp1253", ENC_8BIT, 1253),
    enc(c"cp1254", ENC_8BIT, 1254),
    enc(c"cp1255", ENC_8BIT, 1255),
    enc(c"cp1256", ENC_8BIT, 1256),
    enc(c"cp1257", ENC_8BIT, 1257),
    enc(c"cp1258", ENC_8BIT, 1258),
    enc(c"macroman", ENC_8BIT + ENC_MACROMAN, 0),
    enc(c"hp-roman8", ENC_8BIT, 0),
];

static ENC_ALIAS_TABLE: [Alias; 63] = [
    alias(c"ansi", IDX_LATIN_1),
    alias(c"iso-8859-1", IDX_LATIN_1),
    alias(c"latin2", IDX_ISO_2),
    alias(c"latin3", IDX_ISO_3),
    alias(c"latin4", IDX_ISO_4),
    alias(c"cyrillic", IDX_ISO_5),
    alias(c"arabic", IDX_ISO_6),
    alias(c"greek", IDX_ISO_7),
    alias(c"hebrew", IDX_ISO_8),
    alias(c"latin5", IDX_ISO_9),
    alias(c"turkish", IDX_ISO_9),
    alias(c"latin6", IDX_ISO_10),
    alias(c"nordic", IDX_ISO_10),
    alias(c"thai", IDX_ISO_11),
    alias(c"latin7", IDX_ISO_13),
    alias(c"latin8", IDX_ISO_14),
    alias(c"latin9", IDX_ISO_15),
    alias(c"utf8", IDX_UTF8),
    alias(c"unicode", IDX_UCS2),
    alias(c"ucs2", IDX_UCS2),
    alias(c"ucs2be", IDX_UCS2),
    alias(c"ucs-2be", IDX_UCS2),
    alias(c"ucs2le", IDX_UCS2LE),
    alias(c"utf16", IDX_UTF16),
    alias(c"utf16be", IDX_UTF16),
    alias(c"utf-16be", IDX_UTF16),
    alias(c"utf16le", IDX_UTF16LE),
    alias(c"ucs4", IDX_UCS4),
    alias(c"ucs4be", IDX_UCS4),
    alias(c"ucs-4be", IDX_UCS4),
    alias(c"ucs4le", IDX_UCS4LE),
    alias(c"utf32", IDX_UCS4),
    alias(c"utf-32", IDX_UCS4),
    alias(c"utf32be", IDX_UCS4),
    alias(c"utf-32be", IDX_UCS4),
    alias(c"utf32le", IDX_UCS4LE),
    alias(c"utf-32le", IDX_UCS4LE),
    alias(c"932", IDX_CP932),
    alias(c"949", IDX_CP949),
    alias(c"936", IDX_CP936),
    alias(c"gbk", IDX_CP936),
    alias(c"950", IDX_CP950),
    alias(c"eucjp", IDX_EUC_JP),
    alias(c"unix-jis", IDX_EUC_JP),
    alias(c"ujis", IDX_EUC_JP),
    alias(c"shift-jis", IDX_SJIS),
    alias(c"pck", IDX_SJIS),
    alias(c"euckr", IDX_EUC_KR),
    alias(c"5601", IDX_EUC_KR),
    alias(c"euccn", IDX_EUC_CN),
    alias(c"gb2312", IDX_EUC_CN),
    alias(c"euctw", IDX_EUC_TW),
    alias(c"japan", IDX_EUC_JP),
    alias(c"korea", IDX_EUC_KR),
    alias(c"prc", IDX_EUC_CN),
    alias(c"zh-cn", IDX_EUC_CN),
    alias(c"chinese", IDX_EUC_CN),
    alias(c"zh-tw", IDX_EUC_TW),
    alias(c"taiwan", IDX_EUC_TW),
    alias(c"cp950", IDX_BIG5),
    alias(c"950", IDX_BIG5),
    alias(c"mac", IDX_MACROMAN),
    alias(c"mac-roman", IDX_MACROMAN),
];

/// The name of the encoding `index` of the table, as completion of 'fileencoding' lists them
/// (`get_encoding_name()`).
pub fn name_at(index: usize) -> Option<&'static CStr> {
    ENC_CANON_TABLE.get(index).map(|encoding| encoding.name)
}

fn known(name: &[u8]) -> Option<&'static Encoding> {
    ENC_CANON_TABLE
        .iter()
        .find(|encoding| encoding.name.to_bytes() == name)
}

/// `enc_canon_props()`: the `ENC_` bits of the canonical name `name`. 0 for an unknown one.
pub fn props(name: &[u8]) -> i32 {
    match known(name) {
        Some(encoding) => encoding.props,
        None if name.starts_with(b"2byte-") => ENC_DBCS,
        None if name.starts_with(b"8bit-") || name.starts_with(b"iso-8859-") => ENC_8BIT,
        None => 0,
    }
}

/// `enc_skip()`: the name without a "2byte-" or "8bit-" in front.
pub fn without_kind(name: &[u8]) -> &[u8] {
    &name[encoding_skip_len(name)..]
}

/// `enc_canonize()`: the name that is used for `name` in the options. "default" is the encoding that
/// the locale gave at startup. A NUL ends the name.
pub fn canonize(name: &[u8]) -> Vec<u8> {
    let name = name.split(|&byte| byte == 0).next().unwrap_or_default();
    if name == b"default" {
        return FENC_DEFAULT
            .get()
            .map(CString::into_bytes)
            .unwrap_or_default();
    }
    let (normalized, skip) = normalize_encoding_name(name);
    let suffix = &normalized[skip..];
    if known(suffix).is_some() {
        return suffix.to_vec();
    }
    ENC_ALIAS_TABLE
        .iter()
        .find(|alias| alias.name.to_bytes() == suffix)
        .map(|alias| ENC_CANON_TABLE[alias.canonical].name.to_bytes().to_vec())
        .unwrap_or(normalized)
}

fn normalize_encoding_name(input: &[u8]) -> (Vec<u8>, usize) {
    let mut out: Vec<u8> = input
        .iter()
        .map(|&c| {
            if c == b'_' {
                b'-'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    let skip = encoding_skip_len(&out);
    if out[skip..].starts_with(b"microsoft-cp") {
        out.drain(skip..skip + 10);
    }
    if out[skip..].starts_with(b"iso8859") {
        out.insert(skip + 3, b'-');
    }
    if out[skip..].starts_with(b"iso-8859") && out.get(skip + 8).copied() != Some(b'-') {
        out.insert(skip + 8, b'-');
    }
    if out[skip..].starts_with(b"latin-") {
        out.remove(skip + 5);
    }
    (out, skip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_encoding_name_handles_prefixes_and_aliases() {
        let (norm, skip) = normalize_encoding_name(b"UTF_8");
        assert_eq!((&norm[skip..], skip), (&b"utf-8"[..], 0));

        let (norm, skip) = normalize_encoding_name(b"2byte-Microsoft_CP932");
        assert_eq!((&norm[..], skip), (&b"2byte-cp932"[..], 6));

        let (norm, skip) = normalize_encoding_name(b"ISO885915");
        assert_eq!((&norm[skip..], skip), (&b"iso-8859-15"[..], 0));

        let (norm, skip) = normalize_encoding_name(b"8bit-LATIN_1");
        assert_eq!((&norm[skip..], skip), (&b"latin1"[..], 5));
    }

    #[test]
    fn names_are_canonized_by_table_alias_and_kind() {
        for (name, canonical) in [
            (&b"UTF_8"[..], &b"utf-8"[..]),
            (b"iso88591", b"latin1"),
            (b"8bit-latin-1", b"latin1"),
            (b"custom_enc", b"custom-enc"),
            (b"2byte-custom", b"2byte-custom"),
            (b"UTF8\0rest", b"utf-8"),
            (b"", b""),
        ] {
            assert_eq!(canonize(name), canonical);
        }
        assert_eq!(without_kind(b"2byte-sjis"), b"sjis");
        assert_eq!(without_kind(b"8bit-latin1"), b"latin1");
        assert_eq!(without_kind(b"utf-8"), b"utf-8");
    }

    #[test]
    fn props_come_from_the_table_or_the_kind_in_the_name() {
        assert_eq!(props(b"utf-8"), ENC_UNICODE);
        assert_eq!(props(b"latin1"), ENC_8BIT + ENC_LATIN1);
        assert_eq!(props(b"2byte-custom"), ENC_DBCS);
        assert_eq!(props(b"8bit-custom"), ENC_8BIT);
        assert_eq!(props(b"iso-8859-99"), ENC_8BIT);
        assert_eq!(props(b"custom"), 0);
    }
}
