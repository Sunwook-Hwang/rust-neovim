//! Compile-time addresses that replaced `OptionHost` pointer fields (batch 21 h2): each const is
//! the address the `reovim_option_host` initializer stored, naming the same global or table. The doc
//! comment is the C initializer expression of the removed field.
#![allow(unused_imports)]
use super::*;

/// `&secure`
pub(crate) const SECURE: *const i32 =
    ((&raw mut crate::options::retired::secure).cast_const()).cast();
/// `e_unclosed_expression_sequence`
pub(crate) const UNCLOSED_EXPRESSION: *const u8 =
    crate::options::retired::E_UNCLOSED_EXPRESSION_SEQUENCE
        .as_ptr()
        .cast();
/// `e_unbalanced_groups`
pub(crate) const UNBALANCED_GROUPS: *const u8 =
    crate::options::retired::E_UNBALANCED_GROUPS.as_ptr().cast();
/// `reovim_status_option_error`
pub(crate) const STATUS_ERROR: *mut u8 =
    (&raw mut crate::options::retired::STATUS_OPTION_ERROR).cast();
/// `opt_scl_values`
pub(crate) const SIGN_VALUES: *const *const u8 =
    ((&raw mut crate::options::retired::opt_scl_values).cast_const()).cast();
/// `reovim_string_option_indices`
pub(crate) const STRING_OPTION_INDICES: *const i32 =
    crate::options::retired::STRING_OPTION_INDICES.as_ptr();
/// `&p_bs`
pub(crate) const BACKSPACE: *mut *mut u8 = (&raw mut crate::options::retired::p_bs).cast();
/// `&p_bex`
pub(crate) const BACKUP_EXTENSION: *mut *mut u8 = (&raw mut crate::options::retired::p_bex).cast();
/// `&p_pm`
pub(crate) const PATCH_EXTENSION: *mut *mut u8 = (&raw mut crate::options::retired::p_pm).cast();
/// `&p_breakat`
pub(crate) const BREAKAT: *mut *mut u8 = (&raw mut crate::options::retired::p_breakat).cast();
/// `&p_hlg`
pub(crate) const HELP_LANGUAGE: *mut *mut u8 =
    ((&raw const crate::options::retired::p_hlg).cast_mut()).cast();
/// `&p_km`
pub(crate) const KEYMODEL: *mut *mut u8 = (&raw mut crate::options::retired::p_km).cast();
/// `&p_vfile`
pub(crate) const VERBOSE_FILE: *mut *mut u8 = (&raw const crate::options::retired::p_vfile)
    .cast_mut()
    .cast();
/// `&p_cot`
pub(crate) const COMPLETE_OPTIONS: *mut *mut u8 = (&raw mut crate::options::retired::p_cot).cast();
/// `&km_stopsel`
pub(crate) const KEYMODEL_STOP: *mut bool = (&raw mut crate::options::retired::km_stopsel).cast();
/// `&VIsual_active`
pub(crate) const VISUAL_ACTIVE: *const bool =
    ((&raw mut crate::options::retired::VIsual_active).cast_const()).cast();
/// `e_backupext_and_patchmode_are_equal`
pub(crate) const BACKUP_EQUAL_ERROR: *const u8 =
    crate::options::retired::E_BACKUPEXT_AND_PATCHMODE_ARE_EQUAL
        .as_ptr()
        .cast();
/// `e_showbreak_contains_unprintable_or_wide_character`
pub(crate) const SHOWBREAK_ERROR: *const u8 =
    crate::options::retired::E_SHOWBREAK_CONTAINS_UNPRINTABLE_OR_WIDE_CHARACTER
        .as_ptr()
        .cast();
/// `e_comma_required`
pub(crate) const COMMA_ERROR: *const u8 = crate::options::retired::E_COMMA_REQUIRED.as_ptr().cast();
/// `opt_cot_values`
pub(crate) const COMPLETE_VALUES: *const *const u8 =
    ((&raw mut crate::options::retired::opt_cot_values).cast_const()).cast();
/// `&cot_flags`
pub(crate) const COMPLETE_FLAGS: *mut u32 =
    ((&raw const crate::options::retired::cot_flags).cast_mut()).cast();
/// `&p_isk`
pub(crate) const KEYWORD_GLOBAL: *mut *mut u8 = (&raw mut crate::options::retired::p_isk).cast();
/// `&p_sbr`
pub(crate) const SHOWBREAK: *mut *mut u8 = (&raw mut crate::options::retired::p_sbr).cast();
/// `&p_bkc`
pub(crate) const BACKUPCOPY: *mut *mut u8 = (&raw mut crate::options::retired::p_bkc).cast();
/// `&p_tc`
pub(crate) const TAGCASE: *mut *mut u8 = (&raw mut crate::options::retired::p_tc).cast();
/// `&p_ve`
pub(crate) const VIRTUALEDIT: *mut *mut u8 = (&raw mut crate::options::retired::p_ve).cast();
/// `&p_cia`
pub(crate) const ITEMALIGN: *mut *mut u8 = (&raw mut crate::options::retired::p_cia).cast();
/// `&bkc_flags`
pub(crate) const BACKUP_FLAGS: *mut u32 = (&raw mut crate::options::retired::bkc_flags).cast();
/// `&tc_flags`
pub(crate) const TAG_FLAGS: *mut u32 =
    ((&raw const crate::options::retired::tc_flags).cast_mut()).cast();
/// `&ve_flags`
pub(crate) const VIRTUAL_FLAGS: *mut u32 = (&raw mut crate::options::retired::ve_flags).cast();
/// `&cia_flags`
pub(crate) const ITEMALIGN_FLAGS: *mut u32 = (&raw const crate::options::retired::cia_flags)
    .cast_mut()
    .cast();
/// `&ssop_flags`
pub(crate) const SESSION_FLAGS: *mut u32 =
    ((&raw const crate::options::retired::ssop_flags).cast_mut()).cast();
/// `&spo_flags`
pub(crate) const SPELL_FLAGS: *mut u32 = (&raw mut crate::options::retired::spo_flags).cast();
/// `opt_bkc_values`
pub(crate) const BACKUP_VALUES: *const *const u8 =
    ((&raw mut crate::options::retired::opt_bkc_values).cast_const()).cast();
/// `opt_tc_values`
pub(crate) const TAG_VALUES: *const *const u8 =
    ((&raw mut crate::options::retired::opt_tc_values).cast_const()).cast();
/// `opt_ve_values`
pub(crate) const VIRTUAL_VALUES: *const *const u8 =
    ((&raw mut crate::options::retired::opt_ve_values).cast_const()).cast();
/// `opt_ssop_values`
pub(crate) const SESSION_VALUES: *const *const u8 =
    ((&raw mut crate::options::retired::opt_ssop_values).cast_const()).cast();
/// `opt_spo_values`
pub(crate) const SPELL_VALUES: *const *const u8 =
    ((&raw mut crate::options::retired::opt_spo_values).cast_const()).cast();
/// `&p_magic`
pub(crate) const MAGIC: *const i32 =
    ((&raw mut crate::options::retired::p_magic).cast_const()).cast();
/// `&need_maketitle`
pub(crate) const NEED_TITLE: *mut bool = (&raw mut crate::options::retired::need_maketitle).cast();
/// `&stl_syntax`
pub(crate) const TITLE_SYNTAX: *mut i32 = (&raw mut crate::options::retired::stl_syntax).cast();
/// `&reovim_indent_host`
pub(crate) const INDENT: *const crate::regex::IndentHost =
    (&raw const crate::value::indent::retired::reovim_indent_host).cast();
/// `&p_ea`
pub(crate) const EQUALALWAYS: *const i32 =
    ((&raw mut crate::options::retired::p_ea).cast_const()).cast();
/// `&p_hls`
pub(crate) const HIGHLIGHT_SEARCH: *const i32 = (&raw const crate::options::retired::p_hls).cast();
/// `&p_wh`
pub(crate) const DESIRED_HEIGHT: *const i64 = (&raw const crate::options::retired::p_wh).cast();
/// `&p_wiw`
pub(crate) const DESIRED_WIDTH: *const i64 = (&raw const crate::options::retired::p_wiw).cast();
/// `&p_hh`
pub(crate) const HELP_HEIGHT: *const i64 = (&raw const crate::options::retired::p_hh).cast();
/// `&p_titlelen`
pub(crate) const TITLE_LENGTH: *const i64 =
    ((&raw mut crate::options::retired::p_titlelen).cast_const()).cast();
/// `&p_window`
pub(crate) const WINDOW_LINES: *mut i64 = (&raw mut crate::options::retired::p_window).cast();
/// `&p_uc`
pub(crate) const UPDATE_COUNT: *mut i64 = (&raw mut crate::options::retired::p_uc).cast();
/// `&p_ul`
pub(crate) const UNDO_LEVELS: *mut i64 =
    ((&raw const crate::options::retired::p_ul).cast_mut()).cast();
/// `&Rows`
pub(crate) const SCREEN_ROWS: *const i32 =
    (&raw mut crate::options::retired::Rows).cast_const().cast();
/// `&starting`
pub(crate) const STARTUP: *const i32 =
    ((&raw mut crate::options::retired::starting).cast_const()).cast();
/// `&readonlymode`
pub(crate) const READONLY_MODE: *mut bool = (&raw mut crate::options::retired::readonlymode).cast();
/// `&p_mousescroll`
pub(crate) const MOUSE_SCROLL: *mut *mut u8 =
    (&raw mut crate::options::retired::p_mousescroll).cast();
/// `&p_shada`
pub(crate) const SHADA: *mut *mut u8 = (&raw mut crate::options::retired::p_shada).cast();
/// `&p_lcs`
pub(crate) const LISTCHARS: *mut *mut u8 = (&raw mut crate::options::retired::p_lcs).cast();
/// `&p_fcs`
pub(crate) const FILLCHARS: *mut *mut u8 = (&raw mut crate::options::retired::p_fcs).cast();
/// `&p_mousescroll_vert`
pub(crate) const MOUSE_VERTICAL: *mut i64 =
    ((&raw const crate::options::retired::p_mousescroll_vert).cast_mut()).cast();
/// `&p_mousescroll_hor`
pub(crate) const MOUSE_HORIZONTAL: *mut i64 =
    ((&raw const crate::options::retired::p_mousescroll_hor).cast_mut()).cast();
/// `e_conflicts_with_value_of_listchars`
pub(crate) const LISTCHARS_CONFLICT: *const u8 =
    crate::options::retired::E_CONFLICTS_WITH_VALUE_OF_LISTCHARS
        .as_ptr()
        .cast();
/// `e_conflicts_with_value_of_fillchars`
pub(crate) const FILLCHARS_CONFLICT: *const u8 =
    crate::options::retired::E_CONFLICTS_WITH_VALUE_OF_FILLCHARS
        .as_ptr()
        .cast();
/// `&didset_vim`
pub(crate) const DIDSET_VIM: *const bool =
    ((&raw mut crate::options::retired::didset_vim).cast_const()).cast();
/// `&didset_vimruntime`
pub(crate) const DIDSET_RUNTIME: *const bool =
    ((&raw mut crate::options::retired::didset_vimruntime).cast_const()).cast();
/// `lcs_tab`
pub(crate) const LIST_CHAR_TABLE: *const CharEntry = crate::options::retired::LCS_TAB.0.as_ptr();
/// `fcs_tab`
pub(crate) const FILL_CHAR_TABLE: *const CharEntry = crate::options::retired::FCS_TAB.0.as_ptr();
/// `&lcs_chars`
pub(crate) const LIST_CHAR_STATE: *mut ListChars =
    (&raw mut crate::options::retired::lcs_chars).cast();
/// `&fcs_chars`
pub(crate) const FILL_CHAR_STATE: *mut FillChars =
    (&raw mut crate::options::retired::fcs_chars).cast();
/// `e_wrong_number_of_characters_for_field_str`
pub(crate) const CHAR_COUNT_ERROR: *const u8 =
    crate::options::retired::E_WRONG_NUMBER_OF_CHARACTERS_FOR_FIELD_STR
        .as_ptr()
        .cast();
/// `e_wrong_character_width_for_field_str`
pub(crate) const CHAR_WIDTH_ERROR: *const u8 =
    crate::options::retired::E_WRONG_CHARACTER_WIDTH_FOR_FIELD_STR
        .as_ptr()
        .cast();
/// `reovim_buffer_strings_before_cino`
pub(crate) const BUFFER_STRINGS_BEFORE_CINO: *const usize =
    crate::options::retired::BUFFER_STRINGS_BEFORE_CINO.as_ptr();
/// `reovim_buffer_strings_after_cino`
pub(crate) const BUFFER_STRINGS_AFTER_CINO: *const usize =
    crate::options::retired::BUFFER_STRINGS_AFTER_CINO.as_ptr();
/// `&p_tags`
pub(crate) const TAGS_GLOBAL: *mut *mut u8 =
    ((&raw const crate::options::retired::p_tags).cast_mut()).cast();
/// `&p_path`
pub(crate) const PATH_GLOBAL: *mut *mut u8 =
    ((&raw const crate::options::retired::p_path).cast_mut()).cast();
/// `&p_sps`
pub(crate) const SPELL_SUGGEST_GLOBAL: *mut *mut u8 =
    ((&raw const crate::options::retired::p_sps).cast_mut()).cast();
/// `&p_kp`
pub(crate) const KEYWORD_PROGRAM: *mut *mut u8 = (&raw mut crate::options::retired::p_kp).cast();
/// `&p_bg`
pub(crate) const BACKGROUND: *mut *mut u8 = (&raw mut crate::options::retired::p_bg).cast();
/// `&p_fenc`
pub(crate) const FILE_ENCODING: *mut *mut u8 = (&raw mut crate::options::retired::p_fenc).cast();
/// `&p_enc`
pub(crate) const ENCODING: *mut *mut u8 = (&raw mut crate::options::retired::p_enc).cast();
/// `opt_bt_values`
pub(crate) const BUFFER_TYPE_VALUES: *const *const u8 =
    ((&raw mut crate::options::retired::opt_bt_values).cast_const()).cast();
/// `&set_opt_callback_orig_option`
pub(crate) const COMPLETION_ORIGINAL: *mut *mut u8 =
    &raw mut crate::options::retired::set_opt_callback_orig_option;
/// `&set_opt_callback_func`
pub(crate) const COMPLETION_GETTER: *mut Option<OptionGetter> =
    &raw mut crate::options::retired::set_opt_callback_func;
/// `&expand_eiw`
pub(crate) const EXPAND_EIW: *const bool = &raw const crate::options::retired::expand_eiw;
/// `opt_dip_algorithm_values`
pub(crate) const DIFF_ALGORITHM_VALUES: *const *const u8 =
    ((&raw mut crate::options::retired::opt_dip_algorithm_values).cast_const()).cast();
/// `opt_dip_inline_values`
pub(crate) const DIFF_INLINE_VALUES: *const *const u8 =
    ((&raw mut crate::options::retired::opt_dip_inline_values).cast_const()).cast();
/// `&p_ruf`
pub(crate) const RULER_FORMAT: *mut *mut u8 = (&raw const crate::options::retired::p_ruf)
    .cast_mut()
    .cast();
/// `&ru_wid`
pub(crate) const RULER_WIDTH: *mut i32 = (&raw mut crate::options::retired::ru_wid).cast();
/// `reovim_local_option_fields`
pub(crate) const LOCAL_OPTION_FIELDS: *const LocalOptionField =
    crate::options::retired::LOCAL_OPTION_FIELDS.as_ptr();
/// `reovim_forced_local_option_fields`
pub(crate) const FORCED_LOCAL_OPTION_FIELDS: *const LocalOptionField =
    crate::options::retired::FORCED_LOCAL_OPTION_FIELDS.as_ptr();
/// `&p_mle`
pub(crate) const MODELINE_EXPRESSION: *const i32 =
    ((&raw mut crate::options::retired::p_mle).cast_const()).cast();
/// `&sandbox`
pub(crate) const SANDBOX: *const i32 =
    ((&raw mut crate::options::retired::sandbox).cast_const()).cast();
/// `reovim_insecure_local_fields`
pub(crate) const INSECURE_LOCAL_FIELDS: *const LocalOptionField =
    crate::options::retired::INSECURE_LOCAL_FIELDS.as_ptr();
/// `reovim_insecure_global_fields`
pub(crate) const INSECURE_GLOBAL_FIELDS: *const LocalOptionField =
    crate::options::retired::INSECURE_GLOBAL_FIELDS.as_ptr();
/// `&reovim_decor_provider_host`
pub(crate) const PROVIDERS: *const crate::decoration::ProviderHost =
    (&raw const crate::decoration_provider::REOVIM_DECOR_PROVIDER_HOST.0).cast();
/// `reovim_option_number_rules`
pub(crate) const NUMBER_RULES: *const NumberRule =
    crate::options::retired::OPTION_NUMBER_RULES.as_ptr();
/// `&p_wmh`
pub(crate) const MIN_HEIGHT: *const i64 =
    ((&raw mut crate::options::retired::p_wmh).cast_const()).cast();
/// `&p_wmw`
pub(crate) const MIN_WIDTH: *const i64 =
    ((&raw mut crate::options::retired::p_wmw).cast_const()).cast();
/// `&p_mouse`
pub(crate) const MOUSE_OPTION: *mut *mut u8 =
    ((&raw const crate::options::retired::p_mouse).cast_mut()).cast();
/// `&p_flp`
pub(crate) const FORMATLIST_GLOBAL: *mut *mut u8 = (&raw mut crate::options::retired::p_flp).cast();
/// `&reovim_option_syntax_recursion`
pub(crate) const SYNTAX_RECURSION: *mut i32 =
    &raw mut crate::options::retired::reovim_option_syntax_recursion;
/// `reovim_option_set_value_error`
pub(crate) const SET_VALUE_ERROR: *mut u8 =
    (&raw mut crate::options::retired::SET_VALUE_ERROR).cast();
/// `reovim_option_set_direct_error`
pub(crate) const SET_DIRECT_ERROR: *mut u8 =
    (&raw mut crate::options::retired::SET_DIRECT_ERROR).cast();
/// `reovim_option_set_tty_error`
pub(crate) const SET_TTY_ERROR: *mut u8 = (&raw mut crate::options::retired::SET_TTY_ERROR).cast();
/// `reovim_window_option_copy_fields`
pub(crate) const WINDOW_COPY_FIELDS: *const OptionCopyField =
    crate::options::retired::WINDOW_OPTION_COPY_FIELDS.as_ptr();
/// `reovim_window_option_string_fields`
pub(crate) const WINDOW_STRING_FIELDS: *const usize =
    crate::options::retired::WINDOW_OPTION_STRING_FIELDS.as_ptr();
/// `&p_chi`
pub(crate) const QUICKFIX_HISTORY: *mut i64 =
    ((&raw const crate::options::retired::p_chi).cast_mut()).cast();
/// `&p_lines`
pub(crate) const SCREEN_LINES: *mut i64 = (&raw mut crate::options::retired::p_lines).cast();
/// `&p_columns`
pub(crate) const SCREEN_COLUMNS: *mut i64 = (&raw mut crate::options::retired::p_columns).cast();
/// `&p_sj`
pub(crate) const SCROLL_JUMP: *mut i64 =
    ((&raw const crate::options::retired::p_sj).cast_mut()).cast();
/// `&p_udf`
pub(crate) const UNDO_FILE: *const i32 =
    ((&raw mut crate::options::retired::p_udf).cast_const()).cast();
/// `&updating_screen`
pub(crate) const UPDATING_SCREEN: *const bool =
    (&raw const crate::options::retired::updating_screen).cast();
/// `&escape_chars`
pub(crate) const ESCAPE_CHARACTERS: *const *mut u8 =
    ((&raw mut crate::options::retired::escape_chars).cast_const()).cast();
/// `&p_shm`
pub(crate) const SHORT_MESSAGE: *const *mut u8 =
    ((&raw mut crate::options::retired::p_shm).cast_const()).cast();
/// `&t_colors`
pub(crate) const TERMINAL_COLORS: *const i32 =
    ((&raw mut crate::options::retired::t_colors).cast_const()).cast();
/// `&p_deco`
pub(crate) const DELETE_COMBINE: *mut i32 = (&raw mut crate::options::retired::p_deco).cast();
/// `&p_bin`
pub(crate) const BINARY_GLOBAL: *mut i32 = (&raw mut crate::options::retired::p_bin).cast();
/// `reovim_paste_globals`
pub(crate) const PASTE_GLOBALS: *const *mut i32 = crate::options::retired::PASTE_GLOBALS.0.as_ptr();
/// `&silent_mode`
pub(crate) const OPTION_SILENT: *mut bool = (&raw mut crate::options::retired::silent_mode).cast();
/// `&info_message`
pub(crate) const OPTION_INFO_MESSAGE: *mut bool =
    (&raw mut crate::options::retired::info_message).cast();
/// `&p_verbose`
pub(crate) const OPTION_VERBOSE: *const i64 =
    ((&raw mut crate::options::retired::p_verbose).cast_const()).cast();
/// `&p_cedit`
pub(crate) const CMDLINE_EDIT_OPTION: *const *mut u8 =
    ((&raw mut crate::options::retired::p_cedit).cast_const()).cast();
/// `&p_ep`
pub(crate) const EQUAL_PROGRAM_GLOBAL: *const *mut u8 =
    ((&raw mut crate::options::retired::p_ep).cast_const()).cast();
/// `&p_ffu`
pub(crate) const FIND_FUNCTION_GLOBAL: *const *mut u8 =
    ((&raw mut crate::options::retired::p_ffu).cast_const()).cast();
/// `reovim_option_guard_indices`
pub(crate) const OPTION_GUARD_INDICES: *const i32 =
    crate::options::retired::OPTION_GUARD_INDICES.as_ptr();
/// `reovim_option_fold_fields`
pub(crate) const OPTION_FOLD_FIELDS: *const OptionFoldField =
    crate::options::retired::OPTION_FOLD_FIELDS.as_ptr();
/// `&p_ff`
pub(crate) const FILEFORMAT_GLOBAL: *const *mut u8 =
    ((&raw mut crate::options::retired::p_ff).cast_const()).cast();
/// `&cmdmod.cmod_flags`
pub(crate) const BUFFER_SWAP_FLAGS: *const i32 = (&raw mut crate::options::retired::cmdmod).cast();
/// `&p_ts`
pub(crate) const BUFFER_TABSTOP_GLOBAL: *const i64 =
    ((&raw mut crate::options::retired::p_ts).cast_const()).cast();
/// `&p_vts`
pub(crate) const VARIABLE_TABSTOPS_GLOBAL: *const *mut u8 =
    ((&raw mut crate::options::retired::p_vts).cast_const()).cast();
/// `&p_ma`
pub(crate) const MODIFIABLE_GLOBAL: *const i32 =
    ((&raw mut crate::options::retired::p_ma).cast_const()).cast();
/// `reovim_buffer_help_contexts`
pub(crate) const BUFFER_HELP_CONTEXTS: *const usize =
    crate::options::retired::BUFFER_HELP_CONTEXTS.as_ptr();
/// `reovim_buffer_help_indices`
pub(crate) const BUFFER_HELP_INDICES: *const i32 =
    crate::options::retired::BUFFER_HELP_INDICES.as_ptr();
