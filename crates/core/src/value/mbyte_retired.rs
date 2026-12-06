//! Retired `mbyte.c` (`REOVIM_RUST_CORE`): all 84 non-static C entry points,
//! lookup tables (`utf8len_tab`, `utf8len_tab_zero`), `reovim_mb_unescape_buffer`,
//! `reovim_mbyte_host`, and the file-scope statics previously owned by `mbyte.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::*;
use crate::value::abi_types::EvalFuncData as Data;
use crate::{
    grapheme,
    render::{
        StrCharInfo, reovim_utfc_decode_direct, reovim_utfc_next_direct,
        reovim_utfc_ptr2schar_direct, reovim_utfc_ptrlen2schar_direct,
    },
    text_unicode::{
        CharBounds, reovim_text_allow_break, reovim_text_bom_size, reovim_text_break_after,
        reovim_text_break_before, reovim_text_charlen, reovim_text_cluster_adv,
        reovim_text_clusters, reovim_text_copy_char, reovim_text_cp_bounds,
        reovim_text_mb_unescape, reovim_text_utf_compare,
    },
    unicode::{
        CellInterval, WidthOptions, reovim_mb_class, reovim_string_cells, reovim_unicode_ptr2cells,
        reovim_unicode_ptr2cells_len, reovim_utf_ambiguous, reovim_utf_char2bytes,
        reovim_utf_char2cells, reovim_utf_class, reovim_utf_printable,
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
use reovim_base::typed_refs::{BufferRef, WindowRef};

#[cfg(target_os = "linux")]
use crate::ffi::libc_ext::__errno_location;
#[cfg(target_os = "macos")]
use crate::ffi::libc_ext::__error;
#[cfg(windows)]
use crate::ffi::libc_ext::_errno;
#[cfg(unix)]
use crate::ffi::libc_ext::nl_langinfo;
use crate::ffi::libc_ext::{isalnum, setlocale, strcmp, towlower, towupper};
use crate::grapheme::{utf8proc_grapheme_break, utf8proc_grapheme_break_stateful};
use crate::message::retired::msg::emsg;
use crate::message::retired::msg::msg;
pub use crate::options::option_retired::c_get_ve_flags as get_ve_flags;
use crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_iswordc_tab as vim_iswordc_tab;
pub use crate::upcalls_l5_edit::reovim_upcall_l5e_m_mb_adjustpos as mark_mb_adjustpos;
pub use crate::upcalls_l5_input::reovim_upcall_l5i_st_virtual_active as virtual_active;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later as redraw_all_later;

pub unsafe extern "C" fn schar_from_buf(buf: *const u8, len: usize) -> u32 {
    // SAFETY: Caller passes a valid UTF-8 byte slice `(buf, len)` for screen-char interning.
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_buf(buf, len) }
}

const WIN_W_BUFFER: usize = 8;
const WIN_W_CURSOR: usize = 136;
const BUF_B_ML_LINE_COUNT: usize = 8;
const BUF_B_CHARTAB: usize = 5592;
const BUF_B_P_BIN: usize = 10136;
const BUF_B_P_BOMB: usize = 10140;
const BUF_B_P_FENC: usize = 10400;

const K_SPECIAL: i32 = 128;
const KS_SPECIAL: i32 = 254;
const KE_FILLER: i32 = 88;
const UTF8PROC_CASEFOLD: i32 = 1024;
const MAXCOL: i32 = i32::MAX;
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

// SAFETY: `Encoding` and `Alias` contain pointers to immutable static C strings.
unsafe impl Sync for Encoding {}
// SAFETY: `Alias` contains pointers to immutable static C strings.
unsafe impl Sync for Alias {}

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

const fn enc(name: &'static CStr, props: i32, codepage: i32) -> Encoding {
    Encoding {
        name: name.as_ptr().cast(),
        props,
        codepage,
    }
}

const fn alias(name: &'static CStr, canonical: i32) -> Alias {
    Alias {
        name: name.as_ptr().cast(),
        canonical,
    }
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

static ENC_ALIAS_TABLE: [Alias; 64] = [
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
    Alias {
        name: ptr::null(),
        canonical: 0,
    },
];

pub static reovim_mb_unescape_buffer: SyncCell<[u8; 6]> = SyncCell::new([0; 6]);

static CW_TABLE: SyncCell<*mut CellInterval> = SyncCell::new(ptr::null_mut());
static CW_TABLE_SIZE: SyncCell<usize> = SyncCell::new(0);
static REOVIM_ICONV_STATUS: SyncCell<i32> = SyncCell::new(0);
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
unsafe fn arabic_shape() -> bool {
    // SAFETY: `p_arshape` and `p_tbidi` are main-thread integer option globals.
    unsafe {
        *crate::startup::globals_retired::p_arshape
            .get()
            .cast_const()
            .cast::<i32>()
            != 0
            && *crate::startup::globals_retired::p_tbidi
                .get()
                .cast_const()
                .cast::<i32>()
                == 0
    }
}

pub unsafe extern "C" fn reovim_mbyte_wide_upper(c: i32) -> i32 {
    // SAFETY: `towupper` takes a `wint_t` scalar with no memory preconditions.
    unsafe { towupper(c as u32) as i32 }
}

pub unsafe extern "C" fn reovim_mbyte_wide_lower(c: i32) -> i32 {
    // SAFETY: `towlower` takes a `wint_t` scalar with no memory preconditions.
    unsafe { towlower(c as u32) as i32 }
}

pub(crate) unsafe extern "C" fn reovim_mbyte_boundclass(c: i32) -> i32 {
    crate::utf8proc::boundclass(c)
}

pub unsafe extern "C" fn reovim_mbyte_codeset() -> *const u8 {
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

pub unsafe extern "C" fn reovim_mbyte_locale() -> *const u8 {
    // SAFETY: Querying `setlocale(LC_CTYPE, NULL)` does not mutate locale state.
    unsafe { setlocale(LC_CTYPE, ptr::null()) }
}

pub unsafe extern "C" fn reovim_mbyte_show(text: *const u8) {
    // SAFETY: Caller passes a valid NUL-terminated C string on the main thread.
    unsafe {
        msg(text, 0);
    }
}

pub unsafe extern "C" fn reovim_mbyte_errno() -> i32 {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: `__error()` returns the thread-local `errno` pointer on macOS.
        unsafe { *__error() }
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `__errno_location()` returns the thread-local `errno` pointer on Linux.
        unsafe { *__errno_location() }
    }
    #[cfg(windows)]
    {
        // SAFETY: `_errno()` returns the thread-local `errno` pointer on Windows.
        unsafe { *_errno() }
    }
}

pub unsafe extern "C" fn reovim_mbyte_alnum(c: i32) -> bool {
    // SAFETY: `isalnum` takes a character code with no memory preconditions.
    unsafe { isalnum(c) != 0 }
}

pub unsafe extern "C" fn reovim_mbyte_redraw() {
    // SAFETY: Schedules full redraw on the main thread.
    unsafe {
        redraw_all_later(UPD_NOT_VALID);
    }
}

pub unsafe extern "C" fn reovim_mbyte_width_error(kind: i32, value: i64) {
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
    pub fn encodings() -> *const Encoding {
        ENC_CANON_TABLE.as_ptr()
    }
    #[inline(always)]
    pub fn encodings_len() -> usize {
        ENC_CANON_TABLE.len()
    }
    #[inline(always)]
    pub fn aliases() -> *const Alias {
        ENC_ALIAS_TABLE.as_ptr()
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
        reovim_mbyte_width_error as width_error, schar_from_buf as store,
        utf_char2cells as char_cells,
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
    pub unsafe fn unicode_upper(a0: i32) -> i32 {
        crate::utf8proc::toupper(a0)
    }
    #[inline(always)]
    pub unsafe fn unicode_lower(a0: i32) -> i32 {
        crate::utf8proc::tolower(a0)
    }
    #[inline(always)]
    pub fn current_win() -> *const *mut c_void {
        (crate::startup::globals_retired::curwin
            .get()
            .cast_const()
            .cast::<*mut u8>())
        .cast()
    }
    #[inline(always)]
    pub fn window_cursor() -> usize {
        WIN_W_CURSOR
    }
    #[inline(always)]
    pub fn window_buffer() -> usize {
        WIN_W_BUFFER
    }
    #[inline(always)]
    pub fn iconv_status() -> *mut i32 {
        REOVIM_ICONV_STATUS.get()
    }
    #[inline(always)]
    pub fn errnos() -> *const i32 {
        REOVIM_ICONV_ERRNOS.as_ptr()
    }
    #[inline(always)]
    pub fn buffer_encoding() -> usize {
        BUF_B_P_FENC
    }
    #[inline(always)]
    pub fn buffer_lines() -> usize {
        BUF_B_ML_LINE_COUNT
    }
    #[inline(always)]
    pub fn widths() -> *mut *mut unicode::CellInterval {
        CW_TABLE.get()
    }
    #[inline(always)]
    pub fn widths_len() -> *mut usize {
        CW_TABLE_SIZE.get()
    }
}

pub use super::reovim_enc_canon_props as enc_canon_props;

pub unsafe extern "C" fn bomb_size() -> i32 {
    // SAFETY: `curbuf` is an initialized `buf_T*` on the main thread with valid option fields.
    unsafe {
        let Some(buf_ref) = BufferRef::from_raw(
            *crate::startup::globals_retired::curbuf
                .get()
                .cast_const()
                .cast::<*mut c_void>(),
        ) else {
            return 0;
        };
        let buf = buf_ref.as_ptr().cast::<u8>();
        let fenc = *buf.add(BUF_B_P_FENC).cast::<*const u8>();
        let bomb = *buf.add(BUF_B_P_BOMB).cast::<i32>() != 0;
        let bin = *buf.add(BUF_B_P_BIN).cast::<i32>() != 0;
        reovim_text_bom_size(fenc, bomb, bin)
    }
}

pub use crate::text_unicode::reovim_text_remove_bom as remove_bom;

pub unsafe extern "C" fn mb_get_class(p: *const u8) -> i32 {
    // SAFETY: `curbuf` is initialized and `p` points to a valid UTF-8 byte sequence.
    unsafe {
        let chartab = (*crate::startup::globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*mut u8>())
        .add(BUF_B_CHARTAB)
        .cast::<u64>();
        reovim_mb_class(p, chartab, reovim_unicode_property)
    }
}

pub unsafe extern "C" fn mb_get_class_tab(p: *const u8, chartab: *const u64) -> i32 {
    // SAFETY: `p` points to a valid UTF-8 byte sequence and `chartab` is a valid buffer chartab.
    unsafe {
        let b = *p;
        if utf8len_tab[b as usize] == 1 {
            if b == 0 || b == b' ' || b == b'\t' {
                return 0;
            }
            return if vim_iswordc_tab(b as i32, chartab) {
                2
            } else {
                1
            };
        }
        reovim_mb_class(p, chartab, reovim_unicode_property)
    }
}

pub unsafe extern "C" fn reovim_input_unicode_raw_property(c: i32) -> u32 {
    crate::utf8proc::raw_property_bits(c)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_unicode_property(c: i32) -> u32 {
    crate::utf8proc::unicode_property_bits(c)
}

pub unsafe extern "C" fn utf_char2cells(c: i32) -> i32 {
    if c < 0x80 {
        return 1;
    }
    // SAFETY: Reads main-thread width options and queries Unicode cell width.
    unsafe {
        let options = reovim_width_options();
        reovim_utf_char2cells(c, &raw const options, reovim_unicode_property)
    }
}

pub unsafe extern "C" fn reovim_emoji_like(c: i32) -> bool {
    grapheme::reovim_prop_is_emojilike(crate::utf8proc::boundclass(c))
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

pub unsafe extern "C" fn utf_iscomposing_first(c: i32) -> bool {
    // SAFETY: Queries grapheme-break composing predicate with static callback.
    unsafe { grapheme::reovim_utf_iscomposing_first(c, utf8proc_grapheme_break) }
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
    // SAFETY: Caller passes a valid grapheme state pointer.
    unsafe {
        grapheme::reovim_iscomposing(
            c1,
            c2,
            state,
            utf8proc_grapheme_break_stateful,
            arabic_shape(),
        )
    }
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

pub unsafe extern "C" fn utfc_decode(p: *const u8, len: *mut i32, firstc: *mut i32) -> u32 {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 pointer `p` and writable `len`/`firstc`.
    unsafe {
        let b0 = *p;
        if b0 < 0x80 && (b0 == 0 || *p.add(1) < 0x80) {
            *len = i32::from(b0 != 0);
            *firstc = b0 as i32;
            return ascii_byte_to_schar(b0);
        }
        reovim_utfc_decode_direct(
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

pub extern "C" fn utf_byte2len(b: i32) -> i32 {
    grapheme::reovim_utf_byte2len(b)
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
    // SAFETY: Caller passes a writable output buffer large enough for encoded UTF-8 bytes.
    unsafe {
        if c < 0x80 {
            *buf = c as u8;
            return 1;
        }
        reovim_utf_char2bytes(c, buf)
    }
}

pub unsafe extern "C" fn utf_iscomposing_legacy(c: i32) -> bool {
    grapheme::reovim_utf_iscomposing_legacy(crate::utf8proc::category(c))
}

pub extern "C" fn utf_printable(c: i32) -> bool {
    reovim_utf_printable(c)
}

pub unsafe extern "C" fn utf_class(c: i32) -> i32 {
    // SAFETY: `curbuf` is initialized on the main thread and has a valid `b_chartab` table.
    unsafe {
        let chartab = (*crate::startup::globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*mut u8>())
        .add(BUF_B_CHARTAB)
        .cast::<u64>();
        reovim_utf_class(c, chartab, reovim_unicode_property)
    }
}

pub unsafe extern "C" fn utf_class_tab(c: i32, chartab: *const u64) -> i32 {
    // SAFETY: Caller passes a valid buffer chartab pointer.
    unsafe { reovim_utf_class(c, chartab, reovim_unicode_property) }
}

pub unsafe extern "C" fn utf_ambiguous_width(p: *const u8) -> bool {
    // SAFETY: Caller passes a valid UTF-8 byte sequence pointer.
    unsafe { reovim_utf_ambiguous(p, reovim_unicode_property) }
}

pub unsafe extern "C" fn utf_fold(a: i32) -> i32 {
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

pub unsafe extern "C" fn mb_stricmp(s1: *const u8, s2: *const u8) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated UTF-8 C strings.
    unsafe {
        reovim_text_utf_compare(
            s1,
            s2,
            MAXCOL as usize,
            MAXCOL as usize,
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

pub unsafe extern "C" fn utf_cp_bounds(base: *const u8, p_in: *const u8) -> CharBounds {
    // SAFETY: Caller passes valid `base <= p_in` pointers into a NUL-terminated UTF-8 line.
    unsafe { reovim_text_cp_bounds(base, p_in, i32::MAX) }
}

pub use super::reovim_utf_find_illegal as utf_find_illegal;
pub use crate::text_unicode::reovim_text_valid as utf_valid_string;

pub unsafe extern "C" fn mb_adjust_cursor() {
    // SAFETY: `curwin` and `curbuf` are initialized on the main thread.
    unsafe {
        let (Some(win_ref), Some(buf_ref)) = (
            WindowRef::from_raw(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast_const()
                    .cast::<*mut c_void>(),
            ),
            BufferRef::from_raw(
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast_const()
                    .cast::<*mut c_void>(),
            ),
        ) else {
            return;
        };
        let cursor = win_ref
            .as_ptr()
            .cast::<u8>()
            .add(WIN_W_CURSOR)
            .cast::<Position>();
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

pub unsafe extern "C" fn f_iconv(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    // SAFETY: Vimscript builtin ABI passes valid `argvars`/`rettv` pointers.
    unsafe {
        reovim_f_iconv(argvars, rettv, fptr.null.cast_mut());
    }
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
    // SAFETY: Reads main-thread width table and option globals (`p_ambw`, `p_emoji`).
    unsafe {
        WidthOptions {
            chartab: reovim_chartab(),
            intervals: *CW_TABLE.get(),
            count: *CW_TABLE_SIZE.get(),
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

pub unsafe extern "C" fn f_setcellwidths(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    // SAFETY: Vimscript builtin ABI passes valid `argvars`/`rettv` pointers.
    unsafe {
        reovim_f_setcellwidths(argvars, rettv, fptr.null.cast_mut());
    }
}

pub unsafe extern "C" fn f_getcellwidths(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    // SAFETY: Vimscript builtin ABI passes valid `argvars`/`rettv` pointers.
    unsafe {
        reovim_f_getcellwidths(argvars, rettv, fptr.null.cast_mut());
    }
}

pub unsafe extern "C" fn f_charclass(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: `curbuf` is initialized and Vimscript builtin ABI passes valid `argvars`/`rettv`.
    unsafe {
        let chartab = (*crate::startup::globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*mut u8>())
        .add(BUF_B_CHARTAB)
        .cast::<u64>();
        reovim_upcall_l4e_t_f_charclass(
            argvars.cast(),
            rettv.cast(),
            chartab,
            reovim_unicode_property,
        );
    }
}

pub unsafe extern "C" fn get_encoding_name(_xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: Queries canonical encoding table by index on the main thread.
    unsafe { reovim_get_encoding_name(idx) }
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

pub unsafe extern "C" fn reovim_input_unicode_property(character: i32) -> u32 {
    // SAFETY: delegates to L1 raw unicode property lookup with pure bit packing.
    unsafe { pack_unicode_property(reovim_input_unicode_raw_property(character)) }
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
}
