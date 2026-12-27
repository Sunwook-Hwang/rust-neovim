//! Retired `mbyte.c` (`REOVIM_RUST_CORE`): all 84 non-static C entry points,
//! lookup tables (`utf8len_tab`, `utf8len_tab_zero`),
//! `reovim_mbyte_host`, and the file-scope statics previously owned by `mbyte.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::*;
use crate::value::abi_types::EvalFuncData as Data;
use crate::{
    grapheme,
    text_unicode::{
        bom_size_bytes, reovim_text_allow_break, reovim_text_break_after, reovim_text_break_before,
        reovim_text_charlen, reovim_text_clusters,
    },
    unicode::{CellInterval, reovim_utf_printable},
    utf8::reovim_utf_ptr2len,
};
use core::{ffi::CStr, ptr};
use reovim_base::typed_refs::{buf, win};

use crate::ffi::libc_ext::{towlower, towupper};
use crate::message::emsg_cstr;
pub use crate::options::option_retired::c_get_ve_flags as get_ve_flags;
pub use crate::upcalls_l5_edit::reovim_upcall_l5e_m_mb_adjustpos as mark_mb_adjustpos;
pub use crate::upcalls_l5_input::reovim_upcall_l5i_st_virtual_active as virtual_active;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later as redraw_all_later;

pub unsafe extern "C" fn schar_from_buf(buf: *const u8, len: usize) -> u32 {
    // SAFETY: Caller passes a valid UTF-8 byte slice `(buf, len)` for screen-char interning.
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_buf(buf, len) }
}

/// The glyph of the first grapheme cluster of `text`, the number of bytes of the cluster and its
/// first character. The glyph is 0 for a byte that is not valid UTF-8.
pub fn first_cluster(text: &CStr) -> (u32, usize, i32) {
    let (glyph, length, first) = reovim_base::render::decode_cluster_slice(
        text.to_bytes(),
        reovim_base::grapheme::utf_iscomposing_first,
        |first, second, state| {
            reovim_base::grapheme::composes_with(
                first,
                second,
                state,
                arabic_shape(),
                |first, second, state| {
                    reovim_base::utf8proc::grapheme_break_stateful(first, second, Some(state))
                },
            )
        },
        // SAFETY: `glyph` is readable for its length.
        |glyph| unsafe { schar_from_buf(glyph.as_ptr(), glyph.len()) },
    );
    (glyph, length as usize, first)
}

pub const IOSIZE: usize = 1025;
const UPD_NOT_VALID: i32 = 40;

const ICONV_E2BIG: i32 = 7;
const ICONV_EINVAL: i32 = 22;
#[cfg(target_os = "macos")]
const ICONV_EILSEQ: i32 = 92;
#[cfg(target_os = "linux")]
const ICONV_EILSEQ: i32 = 84;
#[cfg(windows)]
const ICONV_EILSEQ: i32 = 42;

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

static REOVIM_ICONV_STATUS: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(0);
static REOVIM_ICONV_ERRNOS: [i32; 3] = [ICONV_E2BIG, ICONV_EINVAL, ICONV_EILSEQ];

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
    towupper(c as u32) as i32
}

pub extern "C" fn reovim_mbyte_wide_lower(c: i32) -> i32 {
    towlower(c as u32) as i32
}

pub extern "C" fn reovim_mbyte_errno() -> i32 {
    reovim_storage::filesystem_buffered::current_errno()
}

pub extern "C" fn reovim_mbyte_redraw() {
    redraw_all_later(UPD_NOT_VALID);
}

pub extern "C" fn reovim_mbyte_width_error(kind: i32, value: i64) {
    let mut buf = [0u8; 96];
    let Some(err) = format_width_error(kind, value, &mut buf) else {
        return;
    };
    match err {
        WidthError::Static(msg_cstr) => {
            emsg_cstr(msg_cstr);
        }
        WidthError::Formatted(n) => {
            crate::message::semsg_bytes(&buf[..n]);
        }
    }
}

pub mod mbyte_hf {
    use super::*;
    pub use super::{
        reovim_mbyte_errno as get_errno, reovim_mbyte_redraw as redraw,
        reovim_mbyte_wide_lower as wide_lower, reovim_mbyte_wide_upper as wide_upper,
        reovim_mbyte_width_error as width_error, utf_char2cells as char_cells,
    };
    pub use crate::ffi::libc_ext::{
        iconv, iconv_close, iconv_open, tolower as ascii_lower, toupper as ascii_upper,
    };
    pub use crate::options::reovim_check_chars_options as check_options;
    pub use crate::storage::memline::native::ml_get_buf as get_line;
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

#[unsafe(no_mangle)]
pub extern "C" fn reovim_unicode_property(c: i32) -> u32 {
    crate::utf8proc::unicode_property_bits(c)
}

pub use reovim_base::cells::char_cells as utf_char2cells;

pub use crate::text_unicode::reovim_text_char_adv as mb_cptr2char_adv;

pub extern "C" fn utf_iscomposing_first(c: i32) -> bool {
    grapheme::utf_iscomposing_first(c)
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

pub use grapheme::{
    reovim_utfc_ptr2len as utfc_ptr2len, reovim_utfc_ptr2len_len as utfc_ptr2len_len,
};

pub extern "C" fn utf_char2len(c: i32) -> i32 {
    reovim_text_charlen(c)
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

pub extern "C" fn utf_fold(a: i32) -> i32 {
    crate::utf8proc::fold_single(a)
}

pub use super::{
    reovim_mb_isalpha as mb_isalpha, reovim_mb_islower as mb_islower,
    reovim_mb_isupper as mb_isupper, reovim_mb_tolower as mb_tolower,
    reovim_mb_toupper as mb_toupper,
};

pub use super::{reovim_show_utf8 as show_utf8, reovim_utf_head_off as utf_head_off};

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

pub use super::reovim_mb_off_next as mb_off_next;
pub use crate::text_unicode::reovim_text_cp_bounds as utf_cp_bounds_len;

pub use super::reovim_utf_find_illegal as utf_find_illegal;

pub extern "C" fn mb_adjust_cursor() {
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
    unsafe { reovim_text_clusters(str_, 0, false, arabic_shape()) }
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

fn iter_list(list: &crate::value::List) -> impl Iterator<Item = ValueRef<'_>> {
    list.iter().map(ValueRef::from_value)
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
    let Some(list) = eval_args.get(0).and_then(ValueRef::as_list) else {
        mbyte_hf::width_error(0, 0);
        return;
    };
    let mut rows = Vec::<CellInterval>::with_capacity(list.items.len());
    for (index, item_val) in iter_list(list).enumerate() {
        let index = index as i64;
        let Some(row) = item_val.as_list() else {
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
    let old = reovim_base::cells::replace_cellwidths(rows);
    let error = mbyte_hf::check_options();
    if !error.is_null() {
        // SAFETY: `error` is a valid NUL-terminated error string from `check_options()`.
        unsafe { (crate::value::typval_retired::reovim_value_message)(error) };
        let _ = reovim_base::cells::replace_cellwidths(old);
        return;
    }
    crate::unicode::bump_cellwidths_generation();
    super::changed_windows();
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

pub fn get_encoding_name(_xp: &reovim_base::expand::Expand, idx: i32) -> *mut u8 {
    usize::try_from(idx)
        .ok()
        .and_then(reovim_base::encoding::name_at)
        .map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
}

#[cfg(test)]
mod tests {
    use super::*;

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
