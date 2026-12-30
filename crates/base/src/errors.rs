//! Shared error and status message texts (C `e_*` and message globals) as
//! `&CStr` statics.
//!
//! These are `static`, not `const`: like C, callers compare message pointers
//! (`msg == e_interr` decides "Keyboard interrupt"), and only a static gives one
//! address for every reader.
use core::ffi::CStr;

/// `e_invarg`
pub static E_INVARG: &CStr = c"E474: Invalid argument";
/// `e_invarg2`
pub static E_INVARG2: &CStr = c"E475: Invalid argument: %s";
/// `e_invargval`
pub static E_INVARGVAL: &CStr = c"E475: Invalid value for argument %s";
/// `e_invargNval`
pub static E_INVARGNVAL: &CStr = c"E475: Invalid value for argument %s: %s";
/// `e_argreq`
pub static E_ARGREQ: &CStr = c"E471: Argument required";
/// `e_trailing_arg`
pub static E_TRAILING_ARG: &CStr = c"E488: Trailing characters: %s";
/// `e_dictreq`
pub static E_DICTREQ: &CStr = c"E715: Dictionary required";
/// `e_listreq`
pub static E_LISTREQ: &CStr = c"E714: List required";
/// `e_listarg`
pub static E_LISTARG: &CStr = c"E686: Argument of %s must be a List";
/// `e_dictkey`
pub static E_DICTKEY: &CStr = c"E716: Key not present in Dictionary: \"%s\"";
/// `e_illvar`
pub static E_ILLVAR: &CStr = c"E461: Illegal variable name: %s";
/// `e_number_exp`
pub static E_NUMBER_EXP: &CStr = c"E39: Number expected";
/// `e_zerocount`
pub static E_ZEROCOUNT: &CStr = c"E939: Positive count required";
/// `e_val_too_large`
pub static E_VAL_TOO_LARGE: &CStr = c"E1510: Value too large: %s";
/// `e_invalid_value_for_blob_nr`
// `PRIX64` of the C library: nvim's formatter does not know it and prints its letters.
#[cfg(target_os = "macos")]
pub static E_INVALID_VALUE_FOR_BLOB_NR: &CStr = c"E1239: Invalid value for blob: 0xllX";
#[cfg(not(target_os = "macos"))]
pub static E_INVALID_VALUE_FOR_BLOB_NR: &CStr = c"E1239: Invalid value for blob: 0xlX";
/// `e_letwrong`
pub static E_LETWRONG: &CStr = c"E734: Wrong variable type for %s=";
/// `e_cannot_mod`
pub static E_CANNOT_MOD: &CStr = c"E995: Cannot modify existing variable";
/// `e_invalid_line_number_nr`
pub static E_INVALID_LINE_NUMBER_NR: &CStr = c"E966: Invalid line number: %ld";
/// `e_invalid_column_number_nr`
pub static E_INVALID_COLUMN_NUMBER_NR: &CStr = c"E964: Invalid column number: %ld";
/// `e_invrange`
pub static E_INVRANGE: &CStr = c"E16: Invalid range";
/// `e_norange`
pub static E_NORANGE: &CStr = c"E481: No range allowed";
/// `e_invcmd`
pub static E_INVCMD: &CStr = c"E476: Invalid command";
/// `e_noname`
pub static E_NONAME: &CStr = c"E32: No file name";
/// `e_notopen`
pub static E_NOTOPEN: &CStr = c"E484: Can't open file %s";
/// `e_notmp`
pub static E_NOTMP: &CStr = c"E483: Can't get temp file name";
/// `e_cant_read_file_str`
pub static E_CANT_READ_FILE_STR: &CStr = c"E485: Can't read file %s";
/// `e_cannot_read_from_str_2`
pub static E_CANNOT_READ_FROM_STR_2: &CStr = c"E282: Cannot read from \"%s\"";
/// `e_nobufnr`
pub static E_NOBUFNR: &CStr = c"E86: Buffer %lld does not exist";
/// `e_invalid_buffer_name_str`
pub static E_INVALID_BUFFER_NAME_STR: &CStr = c"E158: Invalid buffer name: %s";
/// `e_buffer_is_not_loaded`
pub static E_BUFFER_IS_NOT_LOADED: &CStr = c"E681: Buffer is not loaded";
/// `e_empty_buffer`
pub static E_EMPTY_BUFFER: &CStr = c"E749: Empty buffer";
/// `e_modifiable`
pub static E_MODIFIABLE: &CStr = c"E21: Cannot make changes, 'modifiable' is off";
/// `e_shellempty`
pub static E_SHELLEMPTY: &CStr = c"E91: 'shell' option is empty";
/// `e_wildexpand`
pub static E_WILDEXPAND: &CStr = c"E79: Cannot expand wildcards";
/// `e_resulting_text_too_long`
pub static E_RESULTING_TEXT_TOO_LONG: &CStr = c"E1240: Resulting text too long";
/// `e_noinstext`
pub static E_NOINSTEXT: &CStr = c"E29: No inserted text yet";
/// `e_nolastcmd`
pub static E_NOLASTCMD: &CStr = c"E30: No previous command line";
/// `e_noprevre`
pub static E_NOPREVRE: &CStr = c"E35: No previous regular expression";
/// `e_noident`
pub static E_NOIDENT: &CStr = c"E349: No identifier under cursor";
/// `e_api_error`
pub static E_API_ERROR: &CStr = c"E5555: API call: %s";
/// `e_api_spawn_failed`
pub static E_API_SPAWN_FAILED: &CStr = c"E903: Could not spawn API job";
/// `e_fast_api_disabled`
pub static E_FAST_API_DISABLED: &CStr = c"E5560: %s must not be called in a fast event context";
/// `e_invchan`
pub static E_INVCHAN: &CStr = c"E900: Invalid channel id";
/// `e_invchanjob`
pub static E_INVCHANJOB: &CStr = c"E900: Invalid channel id: not a job";
/// `e_invstream`
pub static E_INVSTREAM: &CStr = c"E906: invalid stream for channel";
/// `e_invstreamrpc`
pub static E_INVSTREAMRPC: &CStr = c"E906: invalid stream for rpc channel, use 'rpc'";
/// `e_jobspawn`
pub static E_JOBSPAWN: &CStr = c"E903: Process failed to start: %s: \"%s\"";
/// `e_streamkey`
pub static E_STREAMKEY: &CStr =
    c"E5210: dict key '%s' already set for buffered stream in channel %llu";
/// `e_invalwindow`
pub static E_INVALWINDOW: &CStr = c"E957: Invalid window number";
/// `e_autocmd_close`
pub static E_AUTOCMD_CLOSE: &CStr = c"E813: Cannot close autocmd window";
/// `e_cannot_change_menus_while_listing`
pub static E_CANNOT_CHANGE_MENUS_WHILE_LISTING: &CStr = c"E1310: Cannot change menus while listing";
/// `e_cannot_define_autocommands_for_all_events`
pub static E_CANNOT_DEFINE_AUTOCOMMANDS_FOR_ALL_EVENTS: &CStr =
    c"E1155: Cannot define autocommands for ALL events";
/// `e_cmdwin`
pub static E_CMDWIN: &CStr = c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits";
/// `e_highlight_group_name_invalid_char`
pub static E_HIGHLIGHT_GROUP_NAME_INVALID_CHAR: &CStr = c"E5248: Invalid character in group name";
/// `e_highlight_group_name_too_long`
pub static E_HIGHLIGHT_GROUP_NAME_TOO_LONG: &CStr = c"E1249: Highlight group name too long";
/// `e_intern2`
pub static E_INTERN2: &CStr = c"E685: Internal error: %s";
/// `e_interr`. Report it with `emsg_interrupted()` only: a copy of it is no interrupt for `:try`.
pub static E_INTERR: &CStr = c"Interrupted";
/// `e_menu_only_exists_in_another_mode`
pub static E_MENU_ONLY_EXISTS_IN_ANOTHER_MODE: &CStr = c"E328: Menu only exists in another mode";
/// `e_no_errors`
pub static E_NO_ERRORS: &CStr = c"E42: No Errors";
/// `e_noabbr`
pub static E_NOABBR: &CStr = c"E24: No such abbreviation";
/// `e_nomap`
pub static E_NOMAP: &CStr = c"E31: No such mapping";
/// `e_outofmem`
pub static E_OUTOFMEM: &CStr = c"E41: Out of memory!";
/// `e_sandbox`
pub static E_SANDBOX: &CStr = c"E48: Not allowed in sandbox";
/// `e_textlock`
pub static E_TEXTLOCK: &CStr = c"E565: Not allowed to change text or change window";
/// `no_lines_msg`: shown for an empty buffer by `g CTRL-G`, `CTRL-G` and on load.
pub static NO_LINES_MSG: &CStr = c"--No lines in buffer--";
