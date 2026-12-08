//! Retired `mbyte.c` (`REOVIM_RUST_CORE`): all 84 non-static C entry points,
//! lookup tables (`utf8len_tab`, `utf8len_tab_zero`), `reovim_mb_unescape_buffer`,
//! `reovim_mbyte_host`, and the file-scope statics previously owned by `mbyte.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::*;
use crate::value::abi_types::EvalFuncData as Data;
use crate::{
    grapheme,
    render::{
        StrCharInfo, reovim_utfc_next_direct, reovim_utfc_ptr2schar_direct,
        reovim_utfc_ptrlen2schar_direct,
    },
    text_unicode::{
        bom_size_bytes, reovim_text_allow_break, reovim_text_break_after, reovim_text_break_before,
        reovim_text_charlen, reovim_text_cluster_adv, reovim_text_clusters, reovim_text_copy_char,
        reovim_text_mb_unescape, reovim_text_utf_compare,
    },
    unicode::{
        CellInterval, WidthOptions, reovim_mb_class, reovim_string_cells, reovim_unicode_ptr2cells,
        reovim_unicode_ptr2cells_len, reovim_utf_ambiguous, reovim_utf_char2cells,
        reovim_utf_printable,
    },
    upcalls_l4_eval::{
        reovim_upcall_l4e_t_chartab as reovim_chartab, reovim_upcall_l4e_t_f_charclass,
    },
    utf8::{reovim_utf_ptr2char, reovim_utf_ptr2len, reovim_utf_ptr2len_len},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::SyncCell;
use reovim_base::typed_refs::{buf, win};

#[cfg(unix)]
use crate::ffi::libc_ext::nl_langinfo;
use crate::ffi::libc_ext::{setlocale, strcmp, towlower, towupper};
use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::message::retired::msg::emsg;
use crate::message::retired::msg::msg;
pub use crate::options::option_retired::c_get_ve_flags as get_ve_flags;
pub use crate::upcalls_l5_edit::reovim_upcall_l5e_m_mb_adjustpos as mark_mb_adjustpos;
pub use crate::upcalls_l5_input::reovim_upcall_l5i_st_virtual_active as virtual_active;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later as redraw_all_later;

pub unsafe extern "C" fn schar_from_buf(buf: *const u8, len: usize) -> u32 {
    // SAFETY: Caller passes a valid UTF-8 byte slice `(buf, len)` for screen-char interning.
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_buf(buf, len) }
}

const K_SPECIAL: i32 = 128;
const KS_SPECIAL: i32 = 254;
const KE_FILLER: i32 = 88;
const UTF8PROC_CASEFOLD: i32 = 1024;
pub const IOSIZE: usize = 1025;
const UPD_NOT_VALID: i32 = 40;

#[cfg(target_os = "macos")]
const CODESET: i32 = 0;
#[cfg(target_os = "linux")]
const CODESET: i32 = 14;

#[cfg(target_os = "macos")]
const LC_CTYPE: i32 = 2;
#[cfg(target_os = "linux")]
const LC_CTYPE: i32 = 0;
#[cfg(windows)]
const LC_CTYPE: i32 = 2;

const ICONV_E2BIG: i32 = 7;
const ICONV_EINVAL: i32 = 22;
#[cfg(target_os = "macos")]
const ICONV_EILSEQ: i32 = 92;
#[cfg(target_os = "linux")]
const ICONV_EILSEQ: i32 = 84;
#[cfg(windows)]
const ICONV_EILSEQ: i32 = 42;

const ENC_8BIT: i32 = 1;
const ENC_DBCS: i32 = 2;
const ENC_UNICODE: i32 = 4;
const ENC_ENDIAN_B: i32 = 16;
const ENC_ENDIAN_L: i32 = 32;
const ENC_2BYTE: i32 = 64;
const ENC_4BYTE: i32 = 128;
const ENC_2WORD: i32 = 256;
const ENC_LATIN1: i32 = 512;
const ENC_LATIN9: i32 = 1024;
const ENC_MACROMAN: i32 = 2048;

const DBCS_DEBUG: i32 = -1;
const DBCS_JPN: i32 = 932;
const DBCS_JPNU: i32 = 9932;
const DBCS_KOR: i32 = 949;
const DBCS_KORU: i32 = 9949;
const DBCS_CHS: i32 = 936;
const DBCS_CHSU: i32 = 9936;
const DBCS_CHT: i32 = 950;
const DBCS_CHTU: i32 = 9950;

const IDX_LATIN_1: i32 = 0;
const IDX_ISO_2: i32 = 1;
const IDX_ISO_3: i32 = 2;
const IDX_ISO_4: i32 = 3;
const IDX_ISO_5: i32 = 4;
const IDX_ISO_6: i32 = 5;
const IDX_ISO_7: i32 = 6;
const IDX_ISO_8: i32 = 7;
const IDX_ISO_9: i32 = 8;
const IDX_ISO_10: i32 = 9;
const IDX_ISO_11: i32 = 10;
const IDX_ISO_13: i32 = 11;
const IDX_ISO_14: i32 = 12;
const IDX_ISO_15: i32 = 13;
const IDX_UTF8: i32 = 16;
const IDX_UCS2: i32 = 17;
const IDX_UCS2LE: i32 = 18;
const IDX_UTF16: i32 = 19;
const IDX_UTF16LE: i32 = 20;
const IDX_UCS4: i32 = 21;
const IDX_UCS4LE: i32 = 22;
const IDX_EUC_JP: i32 = 24;
const IDX_SJIS: i32 = 25;
const IDX_EUC_KR: i32 = 26;
const IDX_EUC_CN: i32 = 27;
const IDX_EUC_TW: i32 = 28;
const IDX_BIG5: i32 = 29;
const IDX_CP932: i32 = 45;
const IDX_CP936: i32 = 46;
const IDX_CP949: i32 = 47;
const IDX_CP950: i32 = 48;
const IDX_MACROMAN: i32 = 57;

pub static utf8len_tab: [u8; 256] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 0?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 1?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 2?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 3?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 4?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 5?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 6?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 7?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 8?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 9?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // A?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // B?
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, // C?
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, // D?
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, // E?
    4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 1, 1, // F?
];

pub static utf8len_tab_zero: [u8; 256] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 0?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 1?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 2?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 3?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 4?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 5?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 6?
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 7?
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // 8?
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // 9?
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // A?
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // B?
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, // C?
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, // D?
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, // E?
    4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 0, 0, // F?
];

const fn enc(name: &'static CStr, props: i32, _codepage: i32) -> Encoding {
    Encoding { name, props }
}

const fn alias(name: &'static CStr, canonical: i32) -> Alias {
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

pub static reovim_mb_unescape_buffer: SyncCell<[u8; 6]> = SyncCell::new([0; 6]);

thread_local! {
    static CELLWIDTHS: core::cell::RefCell<Vec<CellInterval>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

pub(super) fn cellwidths_snapshot() -> Vec<CellInterval> {
    CELLWIDTHS.with(|c| c.borrow().clone())
}

pub(super) fn cellwidths_swap(next: Vec<CellInterval>) -> Vec<CellInterval> {
    CELLWIDTHS.with(|c| core::mem::replace(&mut *c.borrow_mut(), next))
}

fn cellwidths_raw_parts() -> (*const CellInterval, usize) {
    CELLWIDTHS.with(|c| {
        let v = c.borrow();
        if v.is_empty() {
            (ptr::null(), 0)
        } else {
            (v.as_ptr(), v.len())
        }
    })
}

static REOVIM_ICONV_STATUS: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(0);
static REOVIM_ICONV_ERRNOS: [i32; 3] = [ICONV_E2BIG, ICONV_EINVAL, ICONV_EILSEQ];

#[inline]
fn ascii_byte_to_schar(b: u8) -> u32 {
    u32::from_ne_bytes([b, 0, 0, 0])
}

#[inline]
fn ascii_utfc_fast_len(bytes: &[u8]) -> Option<i32> {
    let &b0 = bytes.first()?;
    if b0 == 0 {
        return Some(0);
    }
    if b0 < 0x80 && (bytes.len() == 1 || bytes[1] < 0x80) {
        return Some(1);
    }
    None
}

enum WidthError {
    Static(&'static CStr),
    Formatted(usize),
}

fn format_width_error(kind: i32, value: i64, buf: &mut [u8; 96]) -> Option<WidthError> {
    match kind {
        0 => Some(WidthError::Static(c"E714: List required")),
        1 => Some(WidthError::Formatted(
            crate::message::format_into_stack_buf(
                buf,
                format_args!("E1109: List item {} is not a List", value as i32),
            ),
        )),
        2 => Some(WidthError::Formatted(
            crate::message::format_into_stack_buf(
                buf,
                format_args!(
                    "E1110: List item {} does not contain 3 numbers",
                    value as i32
                ),
            ),
        )),
        3 => Some(WidthError::Formatted(
            crate::message::format_into_stack_buf(
                buf,
                format_args!("E1111: List item {} range invalid", value as i32),
            ),
        )),
        4 => Some(WidthError::Formatted(
            crate::message::format_into_stack_buf(
                buf,
                format_args!("E1112: List item {} cell width invalid", value as i32),
            ),
        )),
        5 => Some(WidthError::Static(
            c"E1114: Only values of 0x80 and higher supported",
        )),
        6 => Some(WidthError::Formatted(
            crate::message::format_into_stack_buf(
                buf,
                format_args!("E1113: Overlapping ranges for 0x{:x}", value as usize),
            ),
        )),
        _ => None,
    }
}

#[inline]
fn arabic_shape() -> bool {
    super::arabic_shaping()
}

pub extern "C" fn reovim_mbyte_wide_upper(c: i32) -> i32 {
    // SAFETY: `towupper` takes a `wint_t` scalar with no memory preconditions.
    unsafe { towupper(c as u32) as i32 }
}

pub extern "C" fn reovim_mbyte_wide_lower(c: i32) -> i32 {
    // SAFETY: `towlower` takes a `wint_t` scalar with no memory preconditions.
    unsafe { towlower(c as u32) as i32 }
}

pub(crate) extern "C" fn reovim_mbyte_boundclass(c: i32) -> i32 {
    crate::utf8proc::boundclass(c)
}

pub extern "C" fn reovim_mbyte_codeset() -> *const u8 {
    #[cfg(unix)]
    {
        // SAFETY: `nl_langinfo(CODESET)` returns a static/locale-owned C string on Unix.
        unsafe { nl_langinfo(CODESET) }
    }
    #[cfg(not(unix))]
    {
        ptr::null()
    }
}

pub extern "C" fn reovim_mbyte_locale() -> *const u8 {
    // SAFETY: Querying `setlocale(LC_CTYPE, NULL)` does not mutate locale state.
    unsafe { setlocale(LC_CTYPE, ptr::null()) }
}

pub unsafe extern "C" fn reovim_mbyte_show(text: *const u8) {
    // SAFETY: Caller passes a valid NUL-terminated C string on the main thread.
    unsafe {
        msg(text, 0);
    }
}

pub extern "C" fn reovim_mbyte_errno() -> i32 {
    reovim_storage::filesystem_buffered::current_errno()
}

pub extern "C" fn reovim_mbyte_alnum(c: i32) -> bool {
    u8::try_from(c).is_ok_and(|b| b.is_ascii_alphanumeric())
}

pub extern "C" fn reovim_mbyte_redraw() {
    // SAFETY: Schedules full redraw on the main thread.
    unsafe {
        redraw_all_later(UPD_NOT_VALID);
    }
}

pub extern "C" fn reovim_mbyte_width_error(kind: i32, value: i64) {
    let mut buf = [0u8; 96];
    let Some(err) = format_width_error(kind, value, &mut buf) else {
        return;
    };
    // SAFETY: Emits translated static or stack-formatted error message on the main thread.
    unsafe {
        match err {
            WidthError::Static(msg_cstr) => {
                emsg(crate::os_shell::reovim_text_gettext(
                    msg_cstr.as_ptr().cast(),
                ));
            }
            WidthError::Formatted(n) => {
                crate::message::semsg_bytes(&buf[..n]);
            }
        }
    }
}

pub mod mbyte_hf {
    use super::*;
    #[inline(always)]
    pub fn encodings() -> &'static [Encoding] {
        &ENC_CANON_TABLE
    }
    #[inline(always)]
    pub fn aliases() -> &'static [Alias] {
        &ENC_ALIAS_TABLE
    }
    #[inline(always)]
    pub fn default_encoding() -> *const *const u8 {
        crate::startup::globals_retired::fenc_default
            .get()
            .cast_const()
            .cast::<*const u8>()
    }
    pub use super::{
        reovim_mbyte_alnum as locale_alnum, reovim_mbyte_codeset as locale_codeset,
        reovim_mbyte_errno as get_errno, reovim_mbyte_locale as locale_setting,
        reovim_mbyte_redraw as redraw, reovim_mbyte_show as show,
        reovim_mbyte_wide_lower as wide_lower, reovim_mbyte_wide_upper as wide_upper,
        reovim_mbyte_width_error as width_error, utf_char2cells as char_cells,
    };
    pub use crate::environment::access::reovim_os_getenv_noalloc as getenv;
    pub use crate::ffi::libc_ext::{
        iconv, iconv_close, iconv_open, tolower as ascii_lower, toupper as ascii_upper,
    };
    pub use crate::options::reovim_check_chars_options as check_options;
    pub use crate::storage::memline::native::ml_get_buf as get_line;
    pub use crate::upcalls_l4_eval::{
        reovim_upcall_l4e_t_ptr2cells as cells, reovim_upcall_l4e_t_vim_isprintc as print,
    };
    pub use crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush as beep;
    #[inline(always)]
    pub fn unicode_upper(a0: i32) -> i32 {
        crate::utf8proc::toupper(a0)
    }
    #[inline(always)]
    pub fn unicode_lower(a0: i32) -> i32 {
        crate::utf8proc::tolower(a0)
    }
    #[inline(always)]
    pub fn iconv_status() -> i32 {
        REOVIM_ICONV_STATUS.load(core::sync::atomic::Ordering::Relaxed)
    }
    #[inline(always)]
    pub fn set_iconv_status(status: i32) {
        REOVIM_ICONV_STATUS.store(status, core::sync::atomic::Ordering::Relaxed);
    }
    #[inline(always)]
    pub fn errnos() -> *const i32 {
        REOVIM_ICONV_ERRNOS.as_ptr()
    }
}

pub use super::reovim_enc_canon_props as enc_canon_props;

pub extern "C" fn bomb_size() -> i32 {
    let Some(live_buf) = crate::value::window::host::curbuf_live() else {
        return 0;
    };
    let bomb = live_buf.read(buf::BOMB) != 0;
    let bin = live_buf.read(buf::BINARY) != 0;
    if !bomb || bin {
        return 0;
    }
    bom_size_bytes(live_buf.read_cstr_bytes(buf::FILEENCODING), bomb, bin)
}

pub use crate::text_unicode::reovim_text_remove_bom as remove_bom;

pub unsafe extern "C" fn mb_get_class(p: *const u8) -> i32 {
    let Some(live_buf) = crate::value::window::host::curbuf_live() else {
        return 0;
    };
    let chartab = live_buf.field_ptr(buf::CHARTAB).cast::<u64>();
    // SAFETY: `curbuf` is initialized and `p` points to a valid UTF-8 byte sequence.
    unsafe { reovim_mb_class(p, chartab, reovim_unicode_property) }
}

pub unsafe extern "C" fn mb_get_class_tab(p: *const u8, chartab: *const u64) -> i32 {
    // SAFETY: `p` is readable through its first decoding boundary and `chartab` is a valid buffer chartab.
    unsafe { reovim_mb_class(p, chartab, reovim_unicode_property) }
}

pub extern "C" fn reovim_input_unicode_raw_property(c: i32) -> u32 {
    crate::utf8proc::raw_property_bits(c)
}

#[unsafe(no_mangle)]
pub extern "C" fn reovim_unicode_property(c: i32) -> u32 {
    crate::utf8proc::unicode_property_bits(c)
}

pub extern "C" fn utf_char2cells(c: i32) -> i32 {
    if c < 0x80 {
        return 1;
    }
    // SAFETY: Reads main-thread width options and queries Unicode cell width.
    unsafe {
        let options = reovim_width_options();
        reovim_utf_char2cells(c, &raw const options, reovim_unicode_property)
    }
}

pub unsafe extern "C" fn utf_ptr2cells(p_in: *const u8) -> i32 {
    // SAFETY: Caller passes a valid pointer to a NUL-terminated UTF-8 byte sequence.
    unsafe {
        if *p_in < 0x80 {
            return 1;
        }
        let options = reovim_width_options();
        reovim_unicode_ptr2cells(p_in, &raw const options, reovim_unicode_property)
    }
}

pub use crate::utf8::reovim_utf_ptr2char_info as utf_ptr2CharInfo_impl;

pub unsafe extern "C" fn utf_ptr2cells_len(p: *const u8, size: i32) -> i32 {
    // SAFETY: Caller passes a valid pointer `p` readable for `size` bytes (when `size > 0`).
    unsafe {
        if size <= 0 || *p < 0x80 {
            return 1;
        }
        let options = reovim_width_options();
        reovim_unicode_ptr2cells_len(p, size, &raw const options, reovim_unicode_property)
    }
}

pub unsafe extern "C" fn mb_string2cells(str_: *const u8) -> usize {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 C string.
    unsafe {
        let options = reovim_width_options();
        reovim_string_cells(
            str_,
            0,
            false,
            &raw const options,
            reovim_unicode_property,
            utf8proc_grapheme_break_stateful,
            arabic_shape(),
        )
    }
}

pub unsafe extern "C" fn mb_string2cells_len(str_: *const u8, size: usize) -> usize {
    // SAFETY: Caller passes a valid pointer readable for `size` bytes.
    unsafe {
        let options = reovim_width_options();
        reovim_string_cells(
            str_,
            size,
            true,
            &raw const options,
            reovim_unicode_property,
            utf8proc_grapheme_break_stateful,
            arabic_shape(),
        )
    }
}

pub unsafe extern "C" fn utf_ptr2char(p_in: *const u8) -> i32 {
    // SAFETY: Caller passes a valid pointer to a UTF-8 byte sequence.
    unsafe {
        let v0 = *p_in;
        if v0 < 0x80 {
            return v0 as i32;
        }
        reovim_utf_ptr2char(p_in)
    }
}

pub unsafe extern "C" fn mb_ptr2char_adv(pp: *mut *const u8) -> i32 {
    // SAFETY: Caller passes a valid mutable cursor into a NUL-terminated UTF-8 string.
    unsafe { reovim_text_cluster_adv(pp, utf8proc_grapheme_break_stateful, arabic_shape()) }
}

pub use crate::text_unicode::reovim_text_char_adv as mb_cptr2char_adv;

pub extern "C" fn utf_iscomposing_first(c: i32) -> bool {
    grapheme::utf_iscomposing_first(c)
}

#[cfg(not(test))]
pub unsafe extern "C" fn utf_composinglike(p1: *const u8, p2: *const u8, state: *mut i32) -> bool {
    // SAFETY: Caller passes valid UTF-8 pointers `p1`/`p2` and grapheme state pointer.
    unsafe {
        if *p2 < 128 {
            return false;
        }
        grapheme::reovim_composinglike(
            p1,
            p2,
            state,
            utf8proc_grapheme_break_stateful,
            arabic_shape(),
        )
    }
}

#[cfg(test)]
pub unsafe extern "C" fn utf_composinglike(
    _p1: *const u8,
    p2: *const u8,
    _state: *mut i32,
) -> bool {
    // SAFETY: Test stub reads 2 bytes of the caller's UTF-8 test buffer.
    unsafe { *p2 == 0xcc && *p2.add(1) == 0x81 }
}

pub unsafe extern "C" fn utf_iscomposing(c1: i32, c2: i32, state: *mut i32) -> bool {
    // SAFETY: Caller passes null or a valid writable grapheme state pointer.
    let state = unsafe { state.as_mut() };
    !crate::utf8proc::grapheme_break_stateful(c1, c2, state)
        || grapheme::reovim_arabic_combine(c1, c2, arabic_shape())
}

pub unsafe extern "C" fn utfc_ptr2schar(p: *const u8, firstc: *mut i32) -> u32 {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 pointer `p` and writable `firstc`.
    unsafe {
        let b0 = *p;
        if b0 < 0x80 && (b0 == 0 || *p.add(1) < 0x80) {
            *firstc = b0 as i32;
            return ascii_byte_to_schar(b0);
        }
        reovim_utfc_ptr2schar_direct(
            p,
            firstc,
            utf_iscomposing_first,
            utf8proc_grapheme_break_stateful,
            arabic_shape(),
            schar_from_buf,
        )
    }
}

pub unsafe extern "C" fn utfc_ptrlen2schar(p: *const u8, len: i32, firstc: *mut i32) -> u32 {
    // SAFETY: Caller passes a valid UTF-8 pointer `p` readable for `len` bytes and writable `firstc`.
    unsafe {
        if len == 1 && *p < 0x80 {
            let b0 = *p;
            *firstc = b0 as i32;
            return ascii_byte_to_schar(b0);
        }
        reovim_utfc_ptrlen2schar_direct(
            p,
            len,
            firstc,
            utf_iscomposing_first,
            utf8proc_grapheme_break_stateful,
            arabic_shape(),
            schar_from_buf,
        )
    }
}

// Exported for plugin `ffi.cdef` callers (plenary.nvim).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_ptr2len(p_in: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 byte pointer.
    unsafe {
        let b0 = *p_in;
        if b0 < 0x80 {
            return i32::from(b0 != 0);
        }
        reovim_utf_ptr2len(p_in)
    }
}

pub unsafe extern "C" fn utf_ptr2len_len(p: *const u8, size: i32) -> i32 {
    // SAFETY: Caller passes a valid UTF-8 byte pointer readable for `size` bytes.
    unsafe {
        if *p < 0x80 {
            return 1;
        }
        reovim_utf_ptr2len_len(p, size)
    }
}

pub unsafe extern "C" fn utfc_ptr2len(p: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 byte pointer.
    unsafe {
        let b0 = *p;
        if b0 == 0 {
            return 0;
        }
        if b0 < 0x80 && *p.add(1) < 0x80 {
            return 1;
        }
        grapheme::reovim_cluster_len(
            p,
            0,
            false,
            utf8proc_grapheme_break_stateful,
            arabic_shape(),
        )
    }
}

pub unsafe extern "C" fn utfc_ptr2len_len(p: *const u8, size: i32) -> i32 {
    if size < 1 {
        return 0;
    }
    // SAFETY: Caller passes a valid UTF-8 byte pointer readable for `size` bytes.
    unsafe {
        let head = core::slice::from_raw_parts(p, (size as usize).min(2));
        if let Some(len) = ascii_utfc_fast_len(head) {
            return len;
        }
        grapheme::reovim_cluster_len(
            p,
            size,
            true,
            utf8proc_grapheme_break_stateful,
            arabic_shape(),
        )
    }
}

pub extern "C" fn utf_char2len(c: i32) -> i32 {
    reovim_text_charlen(c)
}

pub unsafe extern "C" fn utf_char2bytes(c: i32, buf: *mut u8) -> i32 {
    let needed = crate::unicode::char_encoded_len(c);
    // SAFETY: Caller passes a writable output buffer large enough for `needed` (1..=6) UTF-8 bytes.
    let out = unsafe { core::slice::from_raw_parts_mut(buf, needed) };
    crate::unicode::char2bytes_slice(c, out) as i32
}

pub extern "C" fn utf_iscomposing_legacy(c: i32) -> bool {
    grapheme::reovim_utf_iscomposing_legacy(crate::utf8proc::category(c))
}

pub extern "C" fn utf_printable(c: i32) -> bool {
    reovim_utf_printable(c)
}

pub extern "C" fn utf_class(c: i32) -> i32 {
    let Some(live_buf) = crate::value::window::host::curbuf_live() else {
        return 0;
    };
    let chartab = live_buf.read(buf::CHARTAB);
    crate::unicode::utf_class_with(c, &chartab, crate::utf8proc::unicode_property_bits)
}

pub unsafe extern "C" fn utf_class_tab(c: i32, chartab: *const u64) -> i32 {
    static EMPTY: [u64; 4] = [0; 4];
    // SAFETY: Caller passes null or a valid 4-word buffer chartab pointer.
    let table = unsafe { chartab.cast::<[u64; 4]>().as_ref() }.unwrap_or(&EMPTY);
    crate::unicode::utf_class_with(c, table, crate::utf8proc::unicode_property_bits)
}

pub unsafe extern "C" fn utf_ambiguous_width(p: *const u8) -> bool {
    // SAFETY: Caller passes a valid UTF-8 byte sequence pointer.
    unsafe { reovim_utf_ambiguous(p, reovim_unicode_property) }
}

pub extern "C" fn utf_fold(a: i32) -> i32 {
    crate::utf8proc::fold_single(a)
}

pub use super::{
    reovim_mb_isalpha as mb_isalpha, reovim_mb_islower as mb_islower,
    reovim_mb_isupper as mb_isupper, reovim_mb_tolower as mb_tolower,
    reovim_mb_toupper as mb_toupper,
};

pub unsafe extern "C" fn utf_strnicmp(s1: *const u8, s2: *const u8, n1: usize, n2: usize) -> i32 {
    // SAFETY: Caller passes valid byte pointers readable up to `n1`/`n2` (or NUL).
    unsafe {
        reovim_text_utf_compare(
            s1,
            s2,
            n1,
            n2,
            UTF8PROC_CASEFOLD,
            crate::text_unicode::reovim_utf8proc_decompose_casefold,
        )
    }
}

pub use crate::text_unicode::{
    reovim_text_utf_index as mb_utf_index_to_bytes, reovim_text_utflen as mb_utflen,
};

pub unsafe extern "C" fn mb_strnicmp(s1: *const u8, s2: *const u8, nn: usize) -> i32 {
    // SAFETY: Caller passes valid UTF-8 byte pointers readable up to `nn` bytes (or NUL).
    unsafe {
        reovim_text_utf_compare(
            s1,
            s2,
            nn,
            nn,
            UTF8PROC_CASEFOLD,
            crate::text_unicode::reovim_utf8proc_decompose_casefold,
        )
    }
}

pub use super::{reovim_show_utf8 as show_utf8, reovim_utf_head_off as utf_head_off};

pub unsafe extern "C" fn utfc_next_impl(cur: StrCharInfo) -> StrCharInfo {
    // SAFETY: Caller passes a valid `StrCharInfo` cursor.
    unsafe { reovim_utfc_next_direct(cur, utf8proc_grapheme_break_stateful, arabic_shape()) }
}

pub extern "C" fn utf_eat_space(cc: i32) -> bool {
    grapheme::reovim_utf_eat_space(cc)
}

pub extern "C" fn utf_allow_break_before(cc: i32) -> bool {
    reovim_text_break_before(cc)
}

pub extern "C" fn utf_allow_break_after(cc: i32) -> bool {
    reovim_text_break_after(cc)
}

pub extern "C" fn utf_allow_break(cc: i32, ncc: i32) -> bool {
    reovim_text_allow_break(cc, ncc)
}

pub unsafe extern "C" fn mb_copy_char(fp: *mut *const u8, tp: *mut *mut u8) {
    // SAFETY: Caller passes valid source and destination UTF-8 cursor pointers.
    unsafe {
        reovim_text_copy_char(fp, tp, utf8proc_grapheme_break_stateful, arabic_shape());
    }
}

pub use super::reovim_mb_off_next as mb_off_next;
pub use crate::text_unicode::reovim_text_cp_bounds as utf_cp_bounds_len;

pub use super::reovim_utf_find_illegal as utf_find_illegal;
pub use crate::text_unicode::reovim_text_valid as utf_valid_string;

pub unsafe extern "C" fn mb_adjust_cursor() {
    let (Some(win_ref), Some(buf_ref)) = (
        crate::value::window::host::curwin_live(),
        crate::value::window::host::curbuf_live(),
    ) else {
        return;
    };
    let cursor = win_ref.field_ptr(win::CURSOR).cast::<Position>();
    // SAFETY: `curwin` and `curbuf` are initialized on the main thread.
    unsafe {
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_mb_adjustpos(buf_ref.as_ptr(), cursor);
    }
}

pub use super::{
    reovim_mb_check_adjust_col as mb_check_adjust_col, reovim_mb_prevptr as mb_prevptr,
};

pub unsafe extern "C" fn mb_charlen(str_: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 C string.
    unsafe {
        reovim_text_clusters(
            str_,
            0,
            false,
            utf8proc_grapheme_break_stateful,
            arabic_shape(),
        )
    }
}

pub unsafe extern "C" fn mb_charlen_len(str_: *const u8, len: i32) -> i32 {
    // SAFETY: Caller passes a valid UTF-8 pointer readable for `len` bytes.
    unsafe {
        reovim_text_clusters(
            str_,
            len,
            true,
            utf8proc_grapheme_break_stateful,
            arabic_shape(),
        )
    }
}

pub unsafe extern "C" fn mb_unescape(pp: *mut *const u8) -> *const u8 {
    // SAFETY: Caller passes a valid cursor pointer; `reovim_mb_unescape_buffer` is main-thread scratch.
    unsafe {
        reovim_text_mb_unescape(
            pp,
            reovim_mb_unescape_buffer.get().cast(),
            K_SPECIAL,
            KS_SPECIAL,
            KE_FILLER,
        )
    }
}

pub use super::{
    reovim_enc_canonize as enc_canonize, reovim_enc_locale as enc_locale,
    reovim_my_iconv_open as my_iconv_open,
};
pub use crate::text_unicode::reovim_text_encoding_skip as enc_skip;

pub unsafe extern "C" fn f_iconv(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Vimscript builtin ABI passes valid `UNKNOWN`-terminated `argvars` and writable `rettv`.
    let (eval_args, mut ret_val) =
        unsafe { (EvalArgs::from_raw(argvars), ValueMut::from_raw(rettv)) };
    super::f_iconv_live(eval_args, &mut ret_val);
}

pub unsafe extern "C" fn convert_setup(vcp: *mut Conversion, from: *mut u8, to: *mut u8) -> i32 {
    // SAFETY: Caller passes a writable `Conversion*` and valid encoding C strings.
    unsafe { reovim_convert_setup_ext(vcp, from, true, to, true) }
}

pub use super::reovim_convert_setup_ext as convert_setup_ext;

pub unsafe extern "C" fn string_convert(
    vcp: *const Conversion,
    ptr: *mut u8,
    lenp: *mut usize,
) -> *mut u8 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_string_convert_ext(vcp, ptr, lenp, ptr::null_mut()) }
}

pub use super::reovim_string_convert_ext as string_convert_ext;

pub unsafe extern "C" fn reovim_width_options() -> WidthOptions {
    let (intervals, count) = cellwidths_raw_parts();
    // SAFETY: Reads main-thread option globals (`p_ambw`, `p_emoji`) and chartab.
    unsafe {
        WidthOptions {
            chartab: reovim_chartab(),
            intervals,
            count,
            ambiguous: **crate::startup::globals_retired::p_ambw
                .get()
                .cast_const()
                .cast::<*const u8>()
                == b'd',
            emoji: *crate::startup::globals_retired::p_emoji
                .get()
                .cast_const()
                .cast::<i32>()
                != 0,
        }
    }
}

fn list_from_value<'a>(val: ValueRef<'a>) -> Option<&'a crate::value::List> {
    if val.kind() != crate::value::LIST {
        return None;
    }
    // SAFETY: `val.kind() == LIST` guarantees `data.list` is the active union member.
    unsafe { (*val.as_ptr()).data.list.as_ref() }
}

fn iter_list<'a>(list: &'a crate::value::List) -> impl Iterator<Item = ValueRef<'a>> {
    let mut cur = list.first;
    core::iter::from_fn(move || {
        // SAFETY: `cur` is null or points to a live `ListItem` owned by `list`.
        let item: &'a crate::value::ListItem = unsafe { cur.as_ref() }?;
        cur = item.next;
        Some(ValueRef::from_value(&item.value))
    })
}

fn parse_cellwidth_row_numbers(
    nums: impl IntoIterator<Item = i64>,
    index: i64,
) -> Result<CellInterval, (i32, i64)> {
    let mut vals = [0i64; 3];
    let mut count = 0usize;
    for n in nums {
        if count == 0 && n < 128 {
            return Err((5, 0));
        } else if count == 1 && n < vals[0] {
            return Err((3, index));
        } else if count == 2 && !(1..=2).contains(&n) {
            return Err((4, index));
        }
        if count < 3 {
            vals[count] = n;
        }
        count += 1;
    }
    if count != 3 {
        return Err((2, index));
    }
    super::validate_cellwidth_row(vals[0], vals[1], vals[2], index)
        .map_err(|err| err.to_code_and_arg())
}

fn f_setcellwidths_live(eval_args: EvalArgs<'_>) {
    let Some(list) = eval_args.get(0).and_then(list_from_value) else {
        mbyte_hf::width_error(0, 0);
        return;
    };
    let mut rows = Vec::<CellInterval>::with_capacity(list.len.max(0) as usize);
    for (index, item_val) in iter_list(list).enumerate() {
        let index = index as i64;
        let Some(row) = list_from_value(item_val) else {
            mbyte_hf::width_error(1, index);
            return;
        };
        let nums = iter_list(row).map_while(|v| match v.scalar_snapshot() {
            Some(crate::value::ScalarSnapshot::Number(n)) => Some(n),
            _ => None,
        });
        match parse_cellwidth_row_numbers(nums, index) {
            Ok(interval) => rows.push(interval),
            Err((code, arg)) => {
                mbyte_hf::width_error(code, arg);
                return;
            }
        }
    }
    if let Err(err) = super::sort_and_verify_cellwidths(&mut rows) {
        let (code, arg) = err.to_code_and_arg();
        mbyte_hf::width_error(code, arg);
        return;
    }
    let old = cellwidths_swap(rows);
    // SAFETY: Calls main-thread option validation upcall.
    let error = unsafe { mbyte_hf::check_options() };
    if !error.is_null() {
        // SAFETY: `error` is a valid NUL-terminated error string from `check_options()`.
        unsafe { (crate::value::typval_retired::reovim_value_message)(error) };
        let _ = cellwidths_swap(old);
        return;
    }
    crate::unicode::bump_cellwidths_generation();
    // SAFETY: Marks all windows dirty for redraw on the main thread.
    unsafe { super::changed_windows() };
    mbyte_hf::redraw();
}

pub unsafe extern "C" fn f_setcellwidths(args: *mut Value, _rettv: *mut Value, _fptr: Data) {
    // SAFETY: Vimscript builtin ABI passes valid `UNKNOWN`-terminated `argvars` on the main thread.
    let eval_args = unsafe { EvalArgs::from_raw(args) };
    f_setcellwidths_live(eval_args);
}

pub unsafe extern "C" fn f_getcellwidths(_argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Vimscript builtin ABI passes writable `rettv` pointer.
    let mut ret_val = unsafe { ValueMut::from_raw(rettv) };
    super::f_getcellwidths_live(&mut ret_val);
}

pub unsafe extern "C" fn f_charclass(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    let Some(live_buf) = crate::value::window::host::curbuf_live() else {
        return;
    };
    let chartab = live_buf.field_ptr(buf::CHARTAB).cast::<u64>();
    // SAFETY: `curbuf` is initialized and Vimscript builtin ABI passes valid `argvars`/`rettv`.
    unsafe {
        reovim_upcall_l4e_t_f_charclass(
            argvars.cast(),
            rettv.cast(),
            chartab,
            reovim_unicode_property,
        );
    }
}

pub unsafe extern "C" fn get_encoding_name(_xp: *mut c_void, idx: i32) -> *mut u8 {
    reovim_get_encoding_name(idx)
}

pub unsafe extern "C" fn mb_strcmp_ic(ic: bool, s1: *const u8, s2: *const u8) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated UTF-8 C strings.
    unsafe {
        reovim_mb_strcmp_ic(
            ic,
            s1,
            s2,
            UTF8PROC_CASEFOLD,
            crate::text_unicode::reovim_utf8proc_decompose_casefold,
            strcmp,
        )
    }
}

pub fn pack_unicode_property(raw: u32) -> u32 {
    (raw & 7) | (u32::from(crate::grapheme::reovim_prop_is_emojilike((raw >> 8) as i32)) << 3)
}

pub extern "C" fn reovim_input_unicode_property(character: i32) -> u32 {
    pack_unicode_property(reovim_input_unicode_raw_property(character))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_schar_and_fast_utfc_len_helpers() {
        assert_eq!(ascii_byte_to_schar(0), 0);
        assert_eq!(
            ascii_byte_to_schar(b'A'),
            u32::from_ne_bytes([b'A', 0, 0, 0])
        );

        assert_eq!(ascii_utfc_fast_len(b""), None);
        assert_eq!(ascii_utfc_fast_len(b"\0x"), Some(0));
        assert_eq!(ascii_utfc_fast_len(b"a"), Some(1));
        assert_eq!(ascii_utfc_fast_len(b"ab"), Some(1));
        // ASCII followed by non-ASCII (potential combining mark) must take slow path
        assert_eq!(ascii_utfc_fast_len(&[b'e', 0xcc]), None);
        assert_eq!(ascii_utfc_fast_len(&[0xc3, 0xa9]), None);
    }

    #[test]
    fn format_width_error_covers_all_kinds() {
        let mut buf = [0u8; 96];
        assert!(matches!(
            format_width_error(0, 0, &mut buf),
            Some(WidthError::Static(s)) if s == c"E714: List required"
        ));
        assert!(matches!(
            format_width_error(5, 0, &mut buf),
            Some(WidthError::Static(s)) if s == c"E1114: Only values of 0x80 and higher supported"
        ));
        if let Some(WidthError::Formatted(n)) = format_width_error(1, 3, &mut buf) {
            assert_eq!(&buf[..n], b"E1109: List item 3 is not a List");
        } else {
            panic!("expected Formatted for kind 1");
        }
        if let Some(WidthError::Formatted(n)) = format_width_error(6, 0x2600, &mut buf) {
            assert_eq!(&buf[..n], b"E1113: Overlapping ranges for 0x2600");
        } else {
            panic!("expected Formatted for kind 6");
        }
        assert!(format_width_error(99, 0, &mut buf).is_none());
    }

    #[test]
    fn parse_cellwidth_row_numbers_validates_bounds_and_counts() {
        assert_eq!(
            parse_cellwidth_row_numbers([0x100, 0x200, 2], 0),
            Ok(CellInterval {
                first: 0x100,
                last: 0x200,
                width: 2,
            })
        );
        // Below ASCII triggers error 5 immediately even before count check
        assert_eq!(parse_cellwidth_row_numbers([10], 3), Err((5, 0)));
        assert_eq!(parse_cellwidth_row_numbers([0x200, 0x100], 4), Err((3, 4)));
        assert_eq!(
            parse_cellwidth_row_numbers([0x100, 0x200, 3], 2),
            Err((4, 2))
        );
        assert_eq!(parse_cellwidth_row_numbers([0x100, 0x200], 1), Err((2, 1)));
        assert_eq!(
            parse_cellwidth_row_numbers([0x100, 0x200, 1, 99], 5),
            Err((2, 5))
        );
    }
}
