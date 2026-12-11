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
/// `e_noname`
pub const E_NONAME: &CStr = c"E32: No file name";
/// `e_notopen`
pub const E_NOTOPEN: &CStr = c"E484: Can't open file %s";
/// `e_notmp`
pub const E_NOTMP: &CStr = c"E483: Can't get temp file name";
/// `e_cant_read_file_str`
pub const E_CANT_READ_FILE_STR: &CStr = c"E485: Can't read file %s";
/// `e_cannot_read_from_str_2`
pub const E_CANNOT_READ_FROM_STR_2: &CStr = c"E282: Cannot read from \"%s\"";
/// `e_nobufnr`
pub const E_NOBUFNR: &CStr = c"E86: Buffer %lld does not exist";
/// `e_invalid_buffer_name_str`
pub const E_INVALID_BUFFER_NAME_STR: &CStr = c"E158: Invalid buffer name: %s";
/// `e_buffer_is_not_loaded`
pub const E_BUFFER_IS_NOT_LOADED: &CStr = c"E681: Buffer is not loaded";
/// `e_empty_buffer`
pub const E_EMPTY_BUFFER: &CStr = c"E749: Empty buffer";
/// `e_modifiable`
pub const E_MODIFIABLE: &CStr = c"E21: Cannot make changes, 'modifiable' is off";
/// `e_shellempty`
pub const E_SHELLEMPTY: &CStr = c"E91: 'shell' option is empty";
/// `e_wildexpand`
pub const E_WILDEXPAND: &CStr = c"E79: Cannot expand wildcards";
/// `e_resulting_text_too_long`
pub const E_RESULTING_TEXT_TOO_LONG: &CStr = c"E1240: Resulting text too long";
/// `e_noinstext`
pub const E_NOINSTEXT: &CStr = c"E29: No inserted text yet";
/// `e_nolastcmd`
pub const E_NOLASTCMD: &CStr = c"E30: No previous command line";
/// `e_noprevre`
pub const E_NOPREVRE: &CStr = c"E35: No previous regular expression";
/// `e_noident`
pub const E_NOIDENT: &CStr = c"E349: No identifier under cursor";
