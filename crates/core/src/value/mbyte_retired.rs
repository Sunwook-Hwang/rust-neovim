//! Retired `mbyte.c` (`REOVIM_RUST_CORE`): all 84 non-static C entry points,
//! lookup tables (`utf8len_tab`, `utf8len_tab_zero`), `reovim_mb_unescape_buffer`,
//! `reovim_mbyte_host`, and the file-scope statics previously owned by `mbyte.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::*;
use crate::{
    cursor::viewport::retired::reovim_viewport_host,
    grapheme,
    render::{
        StrCharInfo, reovim_utfc_decode_direct, reovim_utfc_next_direct,
        reovim_utfc_ptr2schar_direct, reovim_utfc_ptrlen2schar_direct,
    },
    text_unicode::{
        CharBounds, reovim_text_allow_break, reovim_text_bom_size, reovim_text_break_after,
        reovim_text_break_before, reovim_text_char_adv, reovim_text_charlen,
        reovim_text_cluster_adv, reovim_text_clusters, reovim_text_copy_char,
        reovim_text_cp_bounds, reovim_text_encoding_skip, reovim_text_fold,
        reovim_text_mb_unescape, reovim_text_remove_bom, reovim_text_utf_compare,
        reovim_text_utf_index, reovim_text_utflen, reovim_text_valid,
    },
    unicode::{
        CellInterval, WidthOptions, reovim_mb_class, reovim_string_cells, reovim_unicode_ptr2cells,
        reovim_unicode_ptr2cells_len, reovim_utf_ambiguous, reovim_utf_char2bytes,
        reovim_utf_char2cells, reovim_utf_class, reovim_utf_printable,
    },
    utf8::{
        reovim_utf_ptr2char, reovim_utf_ptr2char_info, reovim_utf_ptr2len, reovim_utf_ptr2len_len,
    },
    value::{
        expression::text::{
            reovim_f_charclass,
            retired::{reovim_chartab, reovim_text_host},
        },
        marks::reovim_mark_mb_adjustpos,
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[cfg(target_os = "linux")]
use crate::ffi::libc_ext::__errno_location;
#[cfg(target_os = "macos")]
use crate::ffi::libc_ext::__error;
#[cfg(windows)]
use crate::ffi::libc_ext::_errno;
#[cfg(unix)]
use crate::ffi::libc_ext::nl_langinfo;
use crate::ffi::{
    libc_ext::{
        iconv, iconv_close, iconv_open, isalnum, setlocale, strcmp, tolower, toupper, towlower,
        towupper,
    },
    utf8proc::{
        utf8proc_decompose_char, utf8proc_get_property, utf8proc_grapheme_break,
        utf8proc_grapheme_break_stateful, utf8proc_tolower, utf8proc_toupper,
    },
};
use crate::input::buffer::retired::beep_flush;
use crate::screen::retired::redraw_all_later;
use crate::storage::memline::native::ml_get_buf;
use crate::ui::retired::msg::emsg;
use crate::ui::retired::msg::msg;
use crate::value::marks::retired::reovim_mark_host;
use crate::value::typval_retired::reovim_value_host;
/// `check_chars_options()` against the option host.
unsafe fn check_chars_options() -> *const u8 {
    unsafe {
        crate::options::reovim_check_chars_options(
            &raw const crate::options::retired::REOVIM_OPTION_HOST.0,
        )
    }
}
use crate::environment::access::reovim_os_getenv_noalloc as os_getenv_noalloc;
pub(crate) use crate::foundations::state_retired::entry_virtual_active as virtual_active;
use crate::grid::retired::entry_schar_from_buf as schar_from_buf;
pub(crate) use crate::options::option_retired::c_get_ve_flags as get_ve_flags;
use crate::value::expression::text::retired::entry_ptr2cells as ptr2cells;
use crate::value::expression::text::retired::entry_vim_isprintc as vim_isprintc;
use crate::value::expression::text::retired::entry_vim_iswordc_tab as vim_iswordc_tab;
pub(crate) use crate::value::marks::retired::entry_mark_mb_adjustpos as mark_mb_adjustpos;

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
pub(crate) const IOSIZE: usize = 1025;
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

// SAFETY: Encoding, Alias, and MbyteHost contain pointers to immutable static tables,
// C globals, and function pointers that are accessed on the Neovim main thread.
unsafe impl Sync for Encoding {}
unsafe impl Sync for Alias {}
unsafe impl Sync for MbyteHost {}

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
pub static mut reovim_mb_unescape_buffer: [u8; 6] = [0; 6];

static mut CW_TABLE: *mut CellInterval = ptr::null_mut();
static mut CW_TABLE_SIZE: usize = 0;
static mut REOVIM_ICONV_STATUS: i32 = 0;
static REOVIM_ICONV_ERRNOS: [i32; 3] = [ICONV_E2BIG, ICONV_EINVAL, ICONV_EILSEQ];

#[inline]
unsafe fn arabic_shape() -> bool {
    unsafe {
        *(&raw const crate::startup::globals_retired::p_arshape).cast::<i32>() != 0
            && *(&raw const crate::startup::globals_retired::p_tbidi).cast::<i32>() == 0
    }
}

#[inline]
unsafe fn prop_boundclass(prop: *const u8) -> i32 {
    unsafe { (*prop.add(21) & 0x3f) as i32 }
}

#[inline]
unsafe fn prop_is_emojilike(prop: *const u8) -> bool {
    unsafe { grapheme::reovim_prop_is_emojilike(prop_boundclass(prop)) }
}

unsafe extern "C" fn reovim_mbyte_ascii_upper(c: i32) -> i32 {
    unsafe { toupper(c) }
}

unsafe extern "C" fn reovim_mbyte_ascii_lower(c: i32) -> i32 {
    unsafe { tolower(c) }
}

unsafe extern "C" fn reovim_mbyte_wide_upper(c: i32) -> i32 {
    unsafe { towupper(c as u32) as i32 }
}

unsafe extern "C" fn reovim_mbyte_wide_lower(c: i32) -> i32 {
    unsafe { towlower(c as u32) as i32 }
}

unsafe extern "C" fn reovim_mbyte_boundclass(c: i32) -> i32 {
    unsafe { prop_boundclass(utf8proc_get_property(c)) }
}

unsafe extern "C" fn reovim_mbyte_codeset() -> *const u8 {
    #[cfg(unix)]
    {
        unsafe { nl_langinfo(CODESET) }
    }
    #[cfg(not(unix))]
    {
        ptr::null()
    }
}

unsafe extern "C" fn reovim_mbyte_getenv(name: *const u8) -> *const u8 {
    unsafe { os_getenv_noalloc(name) }
}

unsafe extern "C" fn reovim_mbyte_locale() -> *const u8 {
    unsafe { setlocale(LC_CTYPE, ptr::null()) }
}

unsafe extern "C" fn reovim_mbyte_line(buf: *mut c_void, line: i32) -> *mut u8 {
    unsafe { ml_get_buf(buf, line) }
}

unsafe extern "C" fn reovim_mbyte_show(text: *const u8) {
    unsafe {
        msg(text, 0);
    }
}

unsafe extern "C" fn reovim_mbyte_print(c: i32) -> bool {
    unsafe { vim_isprintc(c) }
}

unsafe extern "C" fn reovim_mbyte_iconv_open(to: *const u8, from: *const u8) -> *mut c_void {
    unsafe { iconv_open(to, from) }
}

unsafe extern "C" fn reovim_mbyte_iconv_close(fd: *mut c_void) -> i32 {
    unsafe { iconv_close(fd) }
}

unsafe extern "C" fn reovim_mbyte_iconv(
    fd: *mut c_void,
    from: *mut *const u8,
    left: *mut usize,
    to: *mut *mut u8,
    room: *mut usize,
) -> usize {
    unsafe { iconv(fd, from, left, to, room) }
}

unsafe extern "C" fn reovim_mbyte_errno() -> i32 {
    #[cfg(target_os = "macos")]
    {
        unsafe { *__error() }
    }
    #[cfg(target_os = "linux")]
    {
        unsafe { *__errno_location() }
    }
    #[cfg(windows)]
    {
        unsafe { *_errno() }
    }
}

unsafe extern "C" fn reovim_mbyte_alnum(c: i32) -> bool {
    unsafe { isalnum(c) != 0 }
}

unsafe extern "C" fn reovim_mbyte_redraw() {
    unsafe {
        redraw_all_later(UPD_NOT_VALID);
    }
}

unsafe extern "C" fn reovim_mbyte_width_error(kind: i32, value: i64) {
    unsafe {
        let gt = |s: &'static CStr| crate::os_shell::reovim_text_gettext(s.as_ptr().cast());
        let mut buf = [0u8; 96];
        match kind {
            0 => {
                emsg(gt(c"E714: List required"));
            }
            1 => {
                let n = crate::message::format_into_stack_buf(
                    &mut buf,
                    format_args!("E1109: List item {} is not a List", value as i32),
                );
                crate::message::semsg_bytes(&buf[..n]);
            }
            2 => {
                let n = crate::message::format_into_stack_buf(
                    &mut buf,
                    format_args!(
                        "E1110: List item {} does not contain 3 numbers",
                        value as i32
                    ),
                );
                crate::message::semsg_bytes(&buf[..n]);
            }
            3 => {
                let n = crate::message::format_into_stack_buf(
                    &mut buf,
                    format_args!("E1111: List item {} range invalid", value as i32),
                );
                crate::message::semsg_bytes(&buf[..n]);
            }
            4 => {
                let n = crate::message::format_into_stack_buf(
                    &mut buf,
                    format_args!("E1112: List item {} cell width invalid", value as i32),
                );
                crate::message::semsg_bytes(&buf[..n]);
            }
            5 => {
                emsg(gt(c"E1114: Only values of 0x80 and higher supported"));
            }
            6 => {
                let n = crate::message::format_into_stack_buf(
                    &mut buf,
                    format_args!("E1113: Overlapping ranges for 0x{:x}", value as usize),
                );
                crate::message::semsg_bytes(&buf[..n]);
            }
            _ => {}
        }
    }
}

#[unsafe(no_mangle)]
pub static reovim_mbyte_host: MbyteHost = MbyteHost {
    viewport: &raw const reovim_viewport_host,
    cmp_flags: (&raw const crate::startup::globals_retired::cmp_flags).cast::<u32>(),
    compose: utf_composinglike,
    boundclass: reovim_mbyte_boundclass,
    arabic: (&raw const crate::startup::globals_retired::p_arshape).cast::<i32>(),
    bidi: (&raw const crate::startup::globals_retired::p_tbidi).cast::<i32>(),
    io: (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(),
    io_size: IOSIZE,
    utf8_lengths_zero: utf8len_tab_zero.as_ptr(),
    iscomposing: utf_iscomposing_legacy,
    current_buf: ((&raw const crate::startup::globals_retired::curbuf).cast::<*mut u8>()).cast(),
    internal_encoding: (&raw const crate::startup::globals_retired::p_enc).cast::<*mut u8>(),
};

impl MbyteHost {
    #[inline(always)]
    pub(crate) fn values(&self) -> *const ValueHost {
        &raw const reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn encodings(&self) -> *const Encoding {
        ENC_CANON_TABLE.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn encodings_len(&self) -> usize {
        ENC_CANON_TABLE.len()
    }
    #[inline(always)]
    pub(crate) fn aliases(&self) -> *const Alias {
        ENC_ALIAS_TABLE.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn default_encoding(&self) -> *const *const u8 {
        (&raw const crate::startup::globals_retired::fenc_default).cast::<*const u8>()
    }
    #[inline(always)]
    pub(crate) unsafe fn ascii_upper(&self, a0: i32) -> i32 {
        unsafe { reovim_mbyte_ascii_upper(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn ascii_lower(&self, a0: i32) -> i32 {
        unsafe { reovim_mbyte_ascii_lower(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn wide_upper(&self, a0: i32) -> i32 {
        unsafe { reovim_mbyte_wide_upper(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn wide_lower(&self, a0: i32) -> i32 {
        unsafe { reovim_mbyte_wide_lower(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn unicode_upper(&self, a0: i32) -> i32 {
        unsafe { utf8proc_toupper(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn unicode_lower(&self, a0: i32) -> i32 {
        unsafe { utf8proc_tolower(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn store(&self, a0: *const u8, a1: usize) -> u32 {
        unsafe { schar_from_buf(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn locale_codeset(&self) -> *const u8 {
        unsafe { reovim_mbyte_codeset() }
    }
    #[inline(always)]
    pub(crate) unsafe fn locale_setting(&self) -> *const u8 {
        unsafe { reovim_mbyte_locale() }
    }
    #[inline(always)]
    pub(crate) unsafe fn getenv(&self, a0: *const u8) -> *const u8 {
        unsafe { reovim_mbyte_getenv(a0) }
    }
    #[inline(always)]
    pub(crate) fn current_win(&self) -> *const *mut c_void {
        ((&raw const crate::startup::globals_retired::curwin).cast::<*mut u8>()).cast()
    }
    #[inline(always)]
    pub(crate) fn window_cursor(&self) -> usize {
        WIN_W_CURSOR
    }
    #[inline(always)]
    pub(crate) fn window_buffer(&self) -> usize {
        WIN_W_BUFFER
    }
    #[inline(always)]
    pub(crate) unsafe fn get_line(&self, a0: *mut c_void, a1: i32) -> *mut u8 {
        unsafe { reovim_mbyte_line(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn show(&self, a0: *const u8) {
        unsafe { reovim_mbyte_show(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn print(&self, a0: i32) -> bool {
        unsafe { reovim_mbyte_print(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn cells(&self, a0: *const u8) -> i32 {
        unsafe { ptr2cells(a0) }
    }
    #[inline(always)]
    pub(crate) fn iconv_status(&self) -> *mut i32 {
        &raw mut REOVIM_ICONV_STATUS
    }
    #[inline(always)]
    pub(crate) unsafe fn iconv_open(&self, a0: *const u8, a1: *const u8) -> *mut c_void {
        unsafe { reovim_mbyte_iconv_open(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn iconv_close(&self, a0: *mut c_void) -> i32 {
        unsafe { reovim_mbyte_iconv_close(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn iconv(
        &self,
        a0: *mut c_void,
        a1: *mut *const u8,
        a2: *mut usize,
        a3: *mut *mut u8,
        a4: *mut usize,
    ) -> usize {
        unsafe { reovim_mbyte_iconv(a0, a1, a2, a3, a4) }
    }
    #[inline(always)]
    pub(crate) unsafe fn get_errno(&self) -> i32 {
        unsafe { reovim_mbyte_errno() }
    }
    #[inline(always)]
    pub(crate) fn errnos(&self) -> *const i32 {
        REOVIM_ICONV_ERRNOS.as_ptr()
    }
    #[inline(always)]
    pub(crate) unsafe fn char_cells(&self, a0: i32) -> i32 {
        unsafe { utf_char2cells(a0) }
    }
    #[inline(always)]
    pub(crate) fn buffer_encoding(&self) -> usize {
        BUF_B_P_FENC
    }
    #[inline(always)]
    pub(crate) fn buffer_lines(&self) -> usize {
        BUF_B_ML_LINE_COUNT
    }
    #[inline(always)]
    pub(crate) unsafe fn beep(&self) {
        unsafe { beep_flush() }
    }
    #[inline(always)]
    pub(crate) unsafe fn locale_alnum(&self, a0: i32) -> bool {
        unsafe { reovim_mbyte_alnum(a0) }
    }
    #[inline(always)]
    pub(crate) fn widths(&self) -> *mut *mut unicode::CellInterval {
        &raw mut CW_TABLE
    }
    #[inline(always)]
    pub(crate) fn widths_len(&self) -> *mut usize {
        &raw mut CW_TABLE_SIZE
    }
    #[inline(always)]
    pub(crate) unsafe fn width_error(&self, a0: i32, a1: i64) {
        unsafe { reovim_mbyte_width_error(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn check_options(&self) -> *const u8 {
        unsafe { check_chars_options() }
    }
    #[inline(always)]
    pub(crate) unsafe fn redraw(&self) {
        unsafe { reovim_mbyte_redraw() }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn enc_canon_props(name: *const u8) -> i32 {
    unsafe { reovim_enc_canon_props(name, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bomb_size() -> i32 {
    unsafe {
        let buf = *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut u8>();
        let fenc = *buf.add(BUF_B_P_FENC).cast::<*const u8>();
        let bomb = *buf.add(BUF_B_P_BOMB).cast::<i32>() != 0;
        let bin = *buf.add(BUF_B_P_BIN).cast::<i32>() != 0;
        reovim_text_bom_size(fenc, bomb, bin)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn remove_bom(s: *mut u8) {
    unsafe {
        reovim_text_remove_bom(s);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_get_class(p: *const u8) -> i32 {
    unsafe {
        let chartab = (*(&raw const crate::startup::globals_retired::curbuf).cast::<*mut u8>())
            .add(BUF_B_CHARTAB)
            .cast::<u64>();
        reovim_mb_class(p, chartab, reovim_unicode_property)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_get_class_tab(p: *const u8, chartab: *const u64) -> i32 {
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_input_unicode_raw_property(c: i32) -> u32 {
    unsafe {
        let p = utf8proc_get_property(c);
        let b20 = *p.add(20);
        let b21 = *p.add(21);
        let charwidth = ((b20 >> 4) & 3) as u32;
        let ambiguous = if (b20 & 0x40) != 0 { 4u32 } else { 0u32 };
        let boundclass = (b21 & 0x3f) as u32;
        charwidth | ambiguous | (boundclass << 8)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_unicode_property(c: i32) -> u32 {
    unsafe {
        let p = utf8proc_get_property(c);
        let b20 = *p.add(20);
        let charwidth = ((b20 >> 4) & 3) as u32;
        let ambiguous = if (b20 & 0x40) != 0 { 4u32 } else { 0u32 };
        let emoji = if prop_is_emojilike(p) { 8u32 } else { 0u32 };
        charwidth | ambiguous | emoji
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_char2cells(c: i32) -> i32 {
    if c < 0x80 {
        return 1;
    }
    unsafe {
        let options = reovim_width_options();
        reovim_utf_char2cells(c, &raw const options, reovim_unicode_property)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_emoji_like(c: i32) -> bool {
    unsafe { prop_is_emojilike(utf8proc_get_property(c)) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_ptr2cells(p_in: *const u8) -> i32 {
    unsafe {
        if *p_in < 0x80 {
            return 1;
        }
        let options = reovim_width_options();
        reovim_unicode_ptr2cells(p_in, &raw const options, reovim_unicode_property)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_ptr2CharInfo_impl(p: *const u8, len: usize) -> i32 {
    unsafe { reovim_utf_ptr2char_info(p, len) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_ptr2cells_len(p: *const u8, size: i32) -> i32 {
    unsafe {
        if size <= 0 || *p < 0x80 {
            return 1;
        }
        let options = reovim_width_options();
        reovim_unicode_ptr2cells_len(p, size, &raw const options, reovim_unicode_property)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_string2cells(str_: *const u8) -> usize {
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_string2cells_len(str_: *const u8, size: usize) -> usize {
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_ptr2char(p_in: *const u8) -> i32 {
    unsafe {
        let v0 = *p_in;
        if v0 < 0x80 {
            return v0 as i32;
        }
        reovim_utf_ptr2char(p_in)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_ptr2char_adv(pp: *mut *const u8) -> i32 {
    unsafe { reovim_text_cluster_adv(pp, utf8proc_grapheme_break_stateful, arabic_shape()) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_cptr2char_adv(pp: *mut *const u8) -> i32 {
    unsafe { reovim_text_char_adv(pp) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_iscomposing_first(c: i32) -> bool {
    unsafe { grapheme::reovim_utf_iscomposing_first(c, utf8proc_grapheme_break) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_composinglike(p1: *const u8, p2: *const u8, state: *mut i32) -> bool {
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_iscomposing(c1: i32, c2: i32, state: *mut i32) -> bool {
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utfc_ptr2schar(p: *const u8, firstc: *mut i32) -> u32 {
    unsafe {
        let b0 = *p;
        if b0 < 0x80 && (b0 == 0 || *p.add(1) < 0x80) {
            *firstc = b0 as i32;
            let mut cell = 0u32;
            ptr::copy_nonoverlapping(p, (&raw mut cell).cast::<u8>(), 1);
            return cell;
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utfc_decode(p: *const u8, len: *mut i32, firstc: *mut i32) -> u32 {
    unsafe {
        let b0 = *p;
        if b0 < 0x80 && (b0 == 0 || *p.add(1) < 0x80) {
            *len = i32::from(b0 != 0);
            *firstc = b0 as i32;
            let mut cell = 0u32;
            ptr::copy_nonoverlapping(p, (&raw mut cell).cast::<u8>(), 1);
            return cell;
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utfc_ptrlen2schar(p: *const u8, len: i32, firstc: *mut i32) -> u32 {
    unsafe {
        if len == 1 && *p < 0x80 {
            *firstc = *p as i32;
            let mut cell = 0u32;
            ptr::copy_nonoverlapping(p, (&raw mut cell).cast::<u8>(), 1);
            return cell;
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_ptr2len(p_in: *const u8) -> i32 {
    unsafe {
        let b0 = *p_in;
        if b0 < 0x80 {
            return i32::from(b0 != 0);
        }
        reovim_utf_ptr2len(p_in)
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn utf_byte2len(b: i32) -> i32 {
    grapheme::reovim_utf_byte2len(b)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_ptr2len_len(p: *const u8, size: i32) -> i32 {
    unsafe {
        if *p < 0x80 {
            return 1;
        }
        reovim_utf_ptr2len_len(p, size)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utfc_ptr2len(p: *const u8) -> i32 {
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utfc_ptr2len_len(p: *const u8, size: i32) -> i32 {
    unsafe {
        if size < 1 || *p == 0 {
            return 0;
        }
        if *p < 0x80 && (size == 1 || *p.add(1) < 0x80) {
            return 1;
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

#[unsafe(no_mangle)]
pub extern "C" fn utf_char2len(c: i32) -> i32 {
    reovim_text_charlen(c)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_char2bytes(c: i32, buf: *mut u8) -> i32 {
    unsafe {
        if c < 0x80 {
            *buf = c as u8;
            return 1;
        }
        reovim_utf_char2bytes(c, buf)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_iscomposing_legacy(c: i32) -> bool {
    unsafe {
        let category = *utf8proc_get_property(c).cast::<i16>() as i32;
        grapheme::reovim_utf_iscomposing_legacy(category)
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn utf_printable(c: i32) -> bool {
    reovim_utf_printable(c)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_class(c: i32) -> i32 {
    unsafe {
        let chartab = (*(&raw const crate::startup::globals_retired::curbuf).cast::<*mut u8>())
            .add(BUF_B_CHARTAB)
            .cast::<u64>();
        reovim_utf_class(c, chartab, reovim_unicode_property)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_class_tab(c: i32, chartab: *const u64) -> i32 {
    unsafe { reovim_utf_class(c, chartab, reovim_unicode_property) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_ambiguous_width(p: *const u8) -> bool {
    unsafe { reovim_utf_ambiguous(p, reovim_unicode_property) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_fold(a: i32) -> i32 {
    unsafe { reovim_text_fold(a, UTF8PROC_CASEFOLD, utf8proc_decompose_char) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_toupper(a: i32) -> i32 {
    unsafe { reovim_mb_toupper(a, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_islower(a: i32) -> bool {
    unsafe { reovim_mb_islower(a, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_tolower(a: i32) -> i32 {
    unsafe { reovim_mb_tolower(a, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_isupper(a: i32) -> bool {
    unsafe { reovim_mb_isupper(a, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_isalpha(a: i32) -> bool {
    unsafe { reovim_mb_isalpha(a, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_strnicmp(s1: *const u8, s2: *const u8, n1: usize, n2: usize) -> i32 {
    unsafe { reovim_text_utf_compare(s1, s2, n1, n2, UTF8PROC_CASEFOLD, utf8proc_decompose_char) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_utflen(
    s: *const u8,
    len: usize,
    codepoints: *mut usize,
    codeunits: *mut usize,
) {
    unsafe {
        reovim_text_utflen(s, len, codepoints, codeunits);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_utf_index_to_bytes(
    s: *const u8,
    len: usize,
    index: usize,
    use_utf16_units: bool,
) -> isize {
    unsafe { reovim_text_utf_index(s, len, index, use_utf16_units) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_strnicmp(s1: *const u8, s2: *const u8, nn: usize) -> i32 {
    unsafe { reovim_text_utf_compare(s1, s2, nn, nn, UTF8PROC_CASEFOLD, utf8proc_decompose_char) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_stricmp(s1: *const u8, s2: *const u8) -> i32 {
    unsafe {
        reovim_text_utf_compare(
            s1,
            s2,
            MAXCOL as usize,
            MAXCOL as usize,
            UTF8PROC_CASEFOLD,
            utf8proc_decompose_char,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn show_utf8() {
    unsafe {
        reovim_show_utf8(&raw const reovim_mbyte_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_head_off(base_in: *const u8, p_in: *const u8) -> i32 {
    unsafe { reovim_utf_head_off(base_in, p_in, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utfc_next_impl(cur: StrCharInfo) -> StrCharInfo {
    unsafe { reovim_utfc_next_direct(cur, utf8proc_grapheme_break_stateful, arabic_shape()) }
}

#[unsafe(no_mangle)]
pub extern "C" fn utf_eat_space(cc: i32) -> bool {
    grapheme::reovim_utf_eat_space(cc)
}

#[unsafe(no_mangle)]
pub extern "C" fn utf_allow_break_before(cc: i32) -> bool {
    reovim_text_break_before(cc)
}

#[unsafe(no_mangle)]
pub extern "C" fn utf_allow_break_after(cc: i32) -> bool {
    reovim_text_break_after(cc)
}

#[unsafe(no_mangle)]
pub extern "C" fn utf_allow_break(cc: i32, ncc: i32) -> bool {
    reovim_text_allow_break(cc, ncc)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_copy_char(fp: *mut *const u8, tp: *mut *mut u8) {
    unsafe {
        reovim_text_copy_char(fp, tp, utf8proc_grapheme_break_stateful, arabic_shape());
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_off_next(base: *const u8, p: *const u8) -> i32 {
    unsafe { reovim_mb_off_next(base, p, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_cp_bounds_len(
    base: *const u8,
    p_in: *const u8,
    p_len: i32,
) -> CharBounds {
    unsafe { reovim_text_cp_bounds(base, p_in, p_len) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_cp_bounds(base: *const u8, p_in: *const u8) -> CharBounds {
    unsafe { reovim_text_cp_bounds(base, p_in, i32::MAX) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_find_illegal() {
    unsafe {
        reovim_utf_find_illegal(&raw const reovim_mbyte_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn utf_valid_string(s: *const u8, end: *const u8) -> bool {
    unsafe { reovim_text_valid(s, end) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_adjust_cursor() {
    unsafe {
        let cursor = (*(&raw const crate::startup::globals_retired::curwin).cast::<*mut u8>())
            .add(WIN_W_CURSOR)
            .cast::<Position>();
        reovim_mark_mb_adjustpos(
            (*(&raw const crate::startup::globals_retired::curbuf).cast::<*mut u8>()).cast(),
            cursor,
            &raw const reovim_mark_host,
        );
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_check_adjust_col(win_: *mut c_void) {
    unsafe {
        reovim_mb_check_adjust_col(win_, &raw const reovim_mbyte_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_prevptr(line: *mut u8, p: *mut u8) -> *mut u8 {
    unsafe { reovim_mb_prevptr(line, p, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_charlen(str_: *const u8) -> i32 {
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_charlen_len(str_: *const u8, len: i32) -> i32 {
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_unescape(pp: *mut *const u8) -> *const u8 {
    unsafe {
        reovim_text_mb_unescape(
            pp,
            (&raw mut reovim_mb_unescape_buffer).cast(),
            K_SPECIAL,
            KS_SPECIAL,
            KE_FILLER,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn enc_skip(p: *mut u8) -> *mut u8 {
    unsafe { reovim_text_encoding_skip(p) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn enc_canonize(enc: *mut u8) -> *mut u8 {
    unsafe { reovim_enc_canonize(enc, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn enc_locale() -> *mut u8 {
    unsafe { reovim_enc_locale(&raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn my_iconv_open(to: *mut u8, from: *mut u8) -> *mut c_void {
    unsafe { reovim_my_iconv_open(to, from, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_iconv(argvars: *mut Value, rettv: *mut Value, fptr: *mut c_void) {
    unsafe {
        reovim_f_iconv(argvars, rettv, fptr, &raw const reovim_mbyte_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn convert_setup(vcp: *mut Conversion, from: *mut u8, to: *mut u8) -> i32 {
    unsafe { reovim_convert_setup_ext(vcp, from, true, to, true, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn convert_setup_ext(
    vcp: *mut Conversion,
    from: *mut u8,
    from_unicode_is_utf8: bool,
    to: *mut u8,
    to_unicode_is_utf8: bool,
) -> i32 {
    unsafe {
        reovim_convert_setup_ext(
            vcp,
            from,
            from_unicode_is_utf8,
            to,
            to_unicode_is_utf8,
            &raw const reovim_mbyte_host,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn string_convert(
    vcp: *const Conversion,
    ptr: *mut u8,
    lenp: *mut usize,
) -> *mut u8 {
    unsafe {
        reovim_string_convert_ext(
            vcp,
            ptr,
            lenp,
            ptr::null_mut(),
            &raw const reovim_mbyte_host,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn string_convert_ext(
    vcp: *const Conversion,
    ptr: *mut u8,
    lenp: *mut usize,
    unconvlenp: *mut usize,
) -> *mut u8 {
    unsafe { reovim_string_convert_ext(vcp, ptr, lenp, unconvlenp, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_width_options() -> WidthOptions {
    unsafe {
        WidthOptions {
            chartab: reovim_chartab(),
            intervals: CW_TABLE,
            count: CW_TABLE_SIZE,
            ambiguous: **(&raw const crate::startup::globals_retired::p_ambw).cast::<*const u8>()
                == b'd',
            emoji: *(&raw const crate::startup::globals_retired::p_emoji).cast::<i32>() != 0,
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_setcellwidths(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: *mut c_void,
) {
    unsafe {
        reovim_f_setcellwidths(argvars, rettv, fptr, &raw const reovim_mbyte_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcellwidths(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: *mut c_void,
) {
    unsafe {
        reovim_f_getcellwidths(argvars, rettv, fptr, &raw const reovim_mbyte_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_charclass(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
    unsafe {
        let chartab = (*(&raw const crate::startup::globals_retired::curbuf).cast::<*mut u8>())
            .add(BUF_B_CHARTAB)
            .cast::<u64>();
        reovim_f_charclass(
            &raw const reovim_text_host,
            argvars,
            rettv,
            chartab,
            reovim_unicode_property,
        );
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_encoding_name(_xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_encoding_name(idx, &raw const reovim_mbyte_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mb_strcmp_ic(ic: bool, s1: *const u8, s2: *const u8) -> i32 {
    unsafe {
        reovim_mb_strcmp_ic(
            ic,
            s1,
            s2,
            UTF8PROC_CASEFOLD,
            utf8proc_decompose_char,
            strcmp,
        )
    }
}
