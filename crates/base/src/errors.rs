//! Shared error message texts (C `e_*` globals) as `&CStr` constants.
use core::ffi::CStr;

/// `e_invarg`
pub const E_INVARG: &CStr = c"E474: Invalid argument";
/// `e_invarg2`
pub const E_INVARG2: &CStr = c"E475: Invalid argument: %s";
/// `e_invargval`
pub const E_INVARGVAL: &CStr = c"E475: Invalid value for argument %s";
/// `e_invargNval`
pub const E_INVARGNVAL: &CStr = c"E475: Invalid value for argument %s: %s";
/// `e_argreq`
pub const E_ARGREQ: &CStr = c"E471: Argument required";
/// `e_trailing_arg`
pub const E_TRAILING_ARG: &CStr = c"E488: Trailing characters: %s";
/// `e_dictreq`
pub const E_DICTREQ: &CStr = c"E715: Dictionary required";
/// `e_listreq`
pub const E_LISTREQ: &CStr = c"E714: List required";
/// `e_listarg`
pub const E_LISTARG: &CStr = c"E686: Argument of %s must be a List";
/// `e_dictkey`
pub const E_DICTKEY: &CStr = c"E716: Key not present in Dictionary: \"%s\"";
/// `e_illvar`
pub const E_ILLVAR: &CStr = c"E461: Illegal variable name: %s";
/// `e_number_exp`
pub const E_NUMBER_EXP: &CStr = c"E39: Number expected";
/// `e_zerocount`
pub const E_ZEROCOUNT: &CStr = c"E939: Positive count required";
/// `e_val_too_large`
pub const E_VAL_TOO_LARGE: &CStr = c"E1510: Value too large: %s";
/// `e_invalid_value_for_blob_nr`
pub const E_INVALID_VALUE_FOR_BLOB_NR: &CStr = c"E1239: Invalid value for blob: 0xllX";
/// `e_letwrong`
pub const E_LETWRONG: &CStr = c"E734: Wrong variable type for %s=";
/// `e_cannot_mod`
pub const E_CANNOT_MOD: &CStr = c"E995: Cannot modify existing variable";
/// `e_invalid_line_number_nr`
pub const E_INVALID_LINE_NUMBER_NR: &CStr = c"E966: Invalid line number: %ld";
/// `e_invalid_column_number_nr`
pub const E_INVALID_COLUMN_NUMBER_NR: &CStr = c"E964: Invalid column number: %ld";
/// `e_invrange`
pub const E_INVRANGE: &CStr = c"E16: Invalid range";
/// `e_norange`
pub const E_NORANGE: &CStr = c"E481: No range allowed";
/// `e_invcmd`
pub const E_INVCMD: &CStr = c"E476: Invalid command";
