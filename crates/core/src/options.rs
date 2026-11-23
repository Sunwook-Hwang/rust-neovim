//! Option parsing borrows native strings, tables and option storage.
use crate::completion::{CompletionRuntime, PopupItem};
use core::ffi::{CStr, c_void};
use core::ptr;

unsafe extern "C" {
    fn strncmp(
        left: *const core::ffi::c_char,
        right: *const core::ffi::c_char,
        size: usize,
    ) -> core::ffi::c_int;
}

#[repr(C)]
pub struct OptionHost {
    pub windows: *const crate::value::window::WindowHost,
    pub secure: *const i32,
    pub empty: *mut u8,
    pub invalid_argument: *const u8,
    pub unclosed_expression: *const u8,
    pub unbalanced_groups: *const u8,
    pub status_keys: *const u8,
    pub status_error: *mut u8,
    pub status_error_capacity: usize,
    pub sign_values: *const *const u8,
    pub window_sign_option: usize,
    pub window_min_sign_width: usize,
    pub window_max_sign_width: usize,
    pub window_sign_width: usize,
    pub view_index: i32,
    pub session_index: i32,
    pub fileformats_index: i32,
    pub fileformat_index: i32,
    pub option_var: usize,
    pub option_flags: usize,
    pub option_flags_var: usize,
    pub option_values: usize,
    pub option_values_len: usize,
    pub option: unsafe extern "C" fn(i32) -> *mut c_void,
    pub format_illegal: unsafe extern "C" fn(*mut u8, usize, i32),
    pub format_after: unsafe extern "C" fn(*mut u8, usize, i32),
    pub format_field: unsafe extern "C" fn(*mut u8, usize, *const u8, *const u8),
    pub string_option_indices: *const i32,
    pub string_option_count: usize,
    pub backspace: *mut *mut u8,
    pub backup_extension: *mut *mut u8,
    pub patch_extension: *mut *mut u8,
    pub breakat: *mut *mut u8,
    pub help_language: *mut *mut u8,
    pub keymodel: *mut *mut u8,
    pub verbose_file: *mut *mut u8,
    pub complete_options: *mut *mut u8,
    pub breakat_flags: *mut u8,
    pub keymodel_stop: *mut bool,
    pub keymodel_start: *mut bool,
    pub visual_active: *const bool,
    pub preview_active: *const bool,
    pub highlight_initial: *const u8,
    pub backup_equal_error: *const u8,
    pub unsupported_option: *const u8,
    pub showbreak_error: *const u8,
    pub percent_error: *const u8,
    pub comma_error: *const u8,
    pub complete_values: *const *const u8,
    pub complete_flags: *mut u32,
    pub ambiwidth_index: i32,
    pub window_briopt: usize,
    pub window_briopt_list: usize,
    pub window_nrwidth_lines: usize,
    pub buffer_complete: usize,
    pub buffer_complete_flags: usize,
    pub briopt: unsafe extern "C" fn(*mut u8, *mut c_void) -> bool,
    pub all_redraw: unsafe extern "C" fn(i32),
    pub buffer_redraw: unsafe extern "C" fn(i32),
    pub init_chartab: unsafe extern "C" fn() -> i32,
    pub validate_message_grid: unsafe extern "C" fn(),
    pub fill_cursorline_flags: unsafe extern "C" fn(*mut u8, *mut c_void) -> i32,
    pub diffanchors: unsafe extern "C" fn(bool) -> i32,
    pub check_events: unsafe extern "C" fn(*mut u8) -> i32,
    pub valid_filetype: unsafe extern "C" fn(*const u8) -> bool,
    pub fold_expression: unsafe extern "C" fn(*mut c_void) -> bool,
    pub fold_indent: unsafe extern "C" fn(*mut c_void) -> bool,
    pub fold_marker: unsafe extern "C" fn(*mut c_void) -> bool,
    pub fold_diff: unsafe extern "C" fn(*mut c_void) -> bool,
    pub fold_update: unsafe extern "C" fn(*mut c_void),
    pub new_fold_level: unsafe extern "C" fn(),
    pub check_keyword: unsafe extern "C" fn(*mut u8) -> i32,
    pub buffer_chartab: unsafe extern "C" fn(*mut c_void, bool) -> i32,
    pub scriptlocal_name: unsafe extern "C" fn(*mut u8) -> *mut u8,
    pub messages_changed: unsafe extern "C" fn() -> i32,
    pub check_spell_memory: unsafe extern "C" fn() -> i32,
    pub check_spell_suggestion: unsafe extern "C" fn() -> i32,
    pub check_wildmode: unsafe extern "C" fn() -> i32,
    pub verbose_stop: unsafe extern "C" fn(),
    pub verbose_open: unsafe extern "C" fn() -> i32,
    pub compute_columns: unsafe extern "C" fn(),
    pub pointer_cells: unsafe extern "C" fn(*const u8) -> i32,
    pub cluster_length: unsafe extern "C" fn(*const u8) -> i32,
    pub character: unsafe extern "C" fn(*const u8) -> i32,
    pub keyword_global: *mut *mut u8,
    pub fileformats: *mut *mut u8,
    pub showbreak: *mut *mut u8,
    pub backupcopy: *mut *mut u8,
    pub tagcase: *mut *mut u8,
    pub virtualedit: *mut *mut u8,
    pub itemalign: *mut *mut u8,
    pub sessionoptions: *mut *mut u8,
    pub backup_flags: *mut u32,
    pub tag_flags: *mut u32,
    pub virtual_flags: *mut u32,
    pub itemalign_flags: *mut u32,
    pub session_flags: *mut u32,
    pub spell_flags: *mut u32,
    pub backup_values: *const *const u8,
    pub tag_values: *const *const u8,
    pub virtual_values: *const *const u8,
    pub session_values: *const *const u8,
    pub spell_values: *const *const u8,
    pub magic_override: *const i32,
    pub magic: *const i32,
    pub state: *const i32,
    pub window_cursorline_option: usize,
    pub window_cursorline_flags: usize,
    pub window_showbreak: usize,
    pub buffer_format: usize,
    pub buffer_binary: usize,
    pub buffer_terminal: usize,
    pub command_force_format: usize,
    pub command_force_binary: usize,
    pub window_scrolloff: usize,
    pub buffer_backupcopy: usize,
    pub buffer_backup_flags: usize,
    pub buffer_tagcase: usize,
    pub buffer_tag_flags: usize,
    pub buffer_soft_tabstops: usize,
    pub buffer_tabstops: usize,
    pub window_virtualedit: usize,
    pub window_virtual_flags: usize,
    pub window_virtual_column: usize,
    pub syntax_spell_flags: usize,
    pub global_scrolloff: *const i64,
    pub tabline_redraw: *mut bool,
    pub need_title: *mut bool,
    pub title_syntax: *mut i32,
    pub indent: *const crate::regex::IndentHost,
    pub prompt_buffer: unsafe extern "C" fn(*mut c_void) -> bool,
    pub set_fileformat_string: unsafe extern "C" fn(*const u8, i32),
    pub redraw_buffer_status: unsafe extern "C" fn(*mut c_void),
    pub title_changed: unsafe extern "C" fn(),
    pub hex_pair: unsafe extern "C" fn(*const u8) -> i32,
    pub char_cells: unsafe extern "C" fn(i32) -> i32,
    pub glyph_from_char: unsafe extern "C" fn(i32) -> u32,
    pub glyph_from_text: unsafe extern "C" fn(*const u8, *mut i32) -> u32,
    pub option_type: usize,
    pub option_scopes: usize,
    pub buffer_changed: usize,
    pub buffer_is_changed: unsafe extern "C" fn() -> bool,
    pub format_number: unsafe extern "C" fn(*mut u8, usize, i64),
    pub format_quoted: unsafe extern "C" fn(*mut u8, usize, *const u8),
    pub equalalways: *const i32,
    pub highlight_search: *const i32,
    pub desired_height: *const i64,
    pub desired_width: *const i64,
    pub help_height: *const i64,
    pub title_length: *const i64,
    pub window_lines: *mut i64,
    pub update_count: *mut i64,
    pub undo_levels: *mut i64,
    pub screen_rows: *const i32,
    pub startup: *const i32,
    pub readonly_mode: *mut bool,
    pub preview_window_error: unsafe extern "C" fn() -> *const u8,
    pub key_enter: i32,
    pub buffer_listed: usize,
    pub buffer_modified_was_set: usize,
    pub buffer_readonly: usize,
    pub buffer_warned: usize,
    pub buffer_shiftwidth: usize,
    pub buffer_swapfile: usize,
    pub buffer_undolevels: usize,
    pub buffer_help: usize,
    pub window_preview: usize,
    pub window_scrollbind: usize,
    pub window_scrollbind_pos: usize,
    pub window_smoothscroll: usize,
    pub window_blend: usize,
    pub binary_options: unsafe extern "C" fn(i32, i32, i32),
    pub buflisted_event: unsafe extern "C" fn(*mut c_void, bool),
    pub diff_adjust: unsafe extern "C" fn(*mut c_void),
    pub fold_syntax: unsafe extern "C" fn(*mut c_void) -> bool,

    pub show_mode: unsafe extern "C" fn() -> i32,
    pub status_redraw: unsafe extern "C" fn(),
    pub save_file_format: unsafe extern "C" fn(*mut c_void),
    pub invalidate_blends: unsafe extern "C" fn(),
    pub popup_drawn: unsafe extern "C" fn() -> bool,
    pub popup_redraw: unsafe extern "C" fn(),
    pub scrollback_changed: unsafe extern "C" fn(*mut c_void),
    pub check_scrollbind: unsafe extern "C" fn(bool),
    pub get_topline: unsafe extern "C" fn(*mut c_void) -> i32,
    pub parse_cino: unsafe extern "C" fn(*mut c_void),
    pub spell_language: unsafe extern "C" fn(*mut c_void) -> *const u8,
    pub open_swap: unsafe extern "C" fn(*mut c_void),
    pub close_swap: unsafe extern "C" fn(*mut c_void, bool),
    pub open_swapfiles: unsafe extern "C" fn(),

    pub undo_sync: unsafe extern "C" fn(bool),
    pub check_blending: unsafe extern "C" fn(*mut c_void),
    pub mouse_scroll: *mut *mut u8,
    pub shada: *mut *mut u8,
    pub listchars: *mut *mut u8,
    pub fillchars: *mut *mut u8,
    pub mouse_vertical: *mut i64,
    pub mouse_horizontal: *mut i64,
    pub window_listchars: usize,
    pub window_fillchars: usize,
    pub buffer_modifiable: usize,
    pub listchars_conflict: *const u8,
    pub fillchars_conflict: *const u8,
    pub modifiable_error: *const u8,
    pub didset_vim: *const bool,
    pub didset_runtime: *const bool,
    pub completion_callbacks: unsafe extern "C" fn(*mut OptionSet) -> i32,
    pub shada_parameter: unsafe extern "C" fn(i32) -> i32,
    pub format_missing: unsafe extern "C" fn(*mut u8, usize, i32),
    pub set_characters:
        unsafe extern "C" fn(*mut c_void, *const u8, i32, bool, *mut u8, usize) -> *const u8,
    pub valid_spellfile: unsafe extern "C" fn(*const u8) -> bool,
    pub valid_spelllang: unsafe extern "C" fn(*const u8) -> bool,
    pub spell_option: unsafe extern "C" fn() -> *const u8,
    pub unset_environment: unsafe extern "C" fn(*const u8),
    pub redraw_titles: unsafe extern "C" fn(),
    pub memline_flags: unsafe extern "C" fn(*mut c_void),
    pub redraw_buffer: unsafe extern "C" fn(*mut c_void, i32),

    pub redraw_window_line: unsafe extern "C" fn(*mut c_void, i32),

    pub list_char_table: *const CharEntry,
    pub list_char_table_count: usize,
    pub fill_char_table: *const CharEntry,
    pub fill_char_table_count: usize,
    pub list_char_state: *mut ListChars,
    pub fill_char_state: *mut FillChars,
    pub window_list_char_state: usize,
    pub window_fill_char_state: usize,
    pub char_count_error: *const u8,
    pub char_width_error: *const u8,
    pub leadtab_error: *const u8,
    pub glyph_from_string: unsafe extern "C" fn(*const u8) -> u32,
    pub buffer_strings_before_cino: *const usize,
    pub buffer_strings_before_cino_count: usize,
    pub buffer_strings_after_cino: *const usize,
    pub buffer_strings_after_cino_count: usize,
    pub tags_global: *mut *mut u8,
    pub path_global: *mut *mut u8,
    pub spell_suggest_global: *mut *mut u8,
    pub option_immutable: usize,
    pub option_default: usize,
    pub name_buffer: *mut u8,
    pub path_capacity: usize,
    pub expand_environment: unsafe extern "C" fn(*const u8, *mut u8, usize, bool, bool, *const u8),
    pub keyword_program: *mut *mut u8,
    pub find_option_name: unsafe extern "C" fn(*const u8, usize) -> i32,
    pub modeline_index: i32,
    pub user_id: unsafe extern "C" fn() -> u32,
    pub autocomplete_index: i32,
    pub autoread_index: i32,
    pub fsync_index: i32,
    pub scrolloff_index: i32,
    pub sidescrolloff_index: i32,
    pub undolevels_index: i32,
    pub scoped_variable: unsafe extern "C" fn(i32, i32) -> *mut c_void,
    pub background: *mut *mut u8,
    pub file_encoding: *mut *mut u8,
    pub encoding: *mut *mut u8,
    pub insert_mode_global: *mut i64,
    pub search_mode_global: *mut i64,
    pub buffer_keymap: usize,
    pub buffer_insert_mode: usize,
    pub buffer_search_mode: usize,
    pub buffer_type: usize,
    pub buffer_prompt_mark: usize,
    pub window_highlight: usize,
    pub buffer_type_values: *const *const u8,
    pub mark_line: usize,
    pub mark_column: usize,
    pub mark_column_add: usize,
    pub mark_number: usize,
    pub mark_timestamp: usize,
    pub mark_view_top: usize,
    pub mark_view_skip: usize,
    pub mark_additional: usize,
    pub max_line: i32,
    pub comments_index: i32,
    pub no_script_id: i32,
    pub scoped_variable_from:
        unsafe extern "C" fn(i32, i32, *mut c_void, *mut c_void) -> *mut c_void,
    pub canon_encoding: unsafe extern "C" fn(*mut u8) -> *mut u8,
    pub reload_spell: unsafe extern "C" fn(),
    pub init_keymap: unsafe extern "C" fn() -> *mut u8,
    pub status_redraw_buffer: unsafe extern "C" fn(*mut c_void),
    pub init_highlight: unsafe extern "C" fn(bool, bool),
    pub variable_value: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub unlet: unsafe extern "C" fn(*const u8, usize, bool) -> i32,
    pub terminal_theme: unsafe extern "C" fn(*mut c_void, bool),
    pub parse_window_highlight: unsafe extern "C" fn(*const u8, *mut c_void) -> bool,
    pub option_direct: unsafe extern "C" fn(i32, OptionValue, i32, i32),
    pub free_filemark: unsafe extern "C" fn(*mut c_void),
    pub completion_original: *mut *mut u8,
    pub completion_getter: *mut Option<OptionGetter>,
    pub expand_pattern: usize,
    pub expand_eiw: *const bool,
    pub io_buffer: *mut u8,
    pub io_capacity: usize,
    pub diff_algorithm_values: *const *const u8,
    pub diff_algorithm_values_count: usize,
    pub diff_inline_values: *const *const u8,
    pub diff_inline_values_count: usize,
    pub ruler_format: *mut *mut u8,
    pub window_border: *mut *mut u8,
    pub popup_border: *mut *mut u8,
    pub ruler_width: *mut i32,
    pub statusline_index: i32,
    pub window_config_size: usize,
    pub regex_execute: unsafe extern "C" fn(*mut c_void, *const u8, i32) -> i32,
    pub expand_generic: unsafe extern "C" fn(
        *const u8,
        *mut c_void,
        *mut c_void,
        *mut *mut *mut u8,
        *mut i32,
        OptionGetter,
        bool,
    ),
    pub completion_callback: OptionGetter,
    pub listchars_name: OptionGetter,
    pub fillchars_name: OptionGetter,
    pub expand_string_generic:
        unsafe extern "C" fn(*mut OptionExpand, *mut i32, *mut *mut *mut u8) -> i32,
    pub event_name: unsafe extern "C" fn(*mut c_void, i32, bool) -> *mut u8,
    pub format_event_name: unsafe extern "C" fn(*mut u8, usize, bool, *const u8),
    pub configure_float: unsafe extern "C" fn(*mut c_void),
    pub digits_int: unsafe extern "C" fn(*mut *mut u8, bool, i32) -> i32,
    pub init_window_config: unsafe extern "C" fn(*mut c_void),
    pub border_parser: *const crate::api::win_config::Host,
    pub clear_error: unsafe extern "C" fn(*mut crate::decoration::ApiError),
    pub option_size: usize,
    pub option_count: usize,
    pub local_option_fields: *const LocalOptionField,
    pub forced_local_option_fields: *const LocalOptionField,
    pub window_options_size: usize,
    pub variable_error: unsafe extern "C" fn(),
    pub buffer_wrapmargin: usize,
    pub modeline_expression: *const i32,
    pub sandbox: *const i32,
    pub modeline_error: unsafe extern "C" fn() -> *const u8,
    pub modeline_expression_error: unsafe extern "C" fn() -> *const u8,
    pub sandbox_error: *const u8,
    pub foldmethod_index: i32,
    pub wrap_index: i32,
    pub window_diff: usize,
    pub window_grid_blending: usize,
    pub highlight_changed: unsafe extern "C" fn(),

    pub insecure_local_fields: *const LocalOptionField,
    pub insecure_global_fields: *const LocalOptionField,
    pub buffer_soft_tabstop_text: usize,
    pub buffer_tabstop_text: usize,
    pub window_highlight_namespace: usize,
    pub window_winhl_namespace: usize,
    pub window_highlight_dirty: usize,
    pub providers: *const crate::decoration::ProviderHost,
    pub highlight_groups: *const crate::highlight_group::GroupHost,
    pub create_namespace: unsafe extern "C" fn() -> i32,
    pub define_highlight: unsafe extern "C" fn(i32, i32, crate::highlight::HlAttrs, i32),
    pub number_rules: *const NumberRule,
    pub min_height: *const i64,
    pub min_width: *const i64,
    pub positive_error: *const u8,
    pub height_error: *const u8,
    pub width_error: *const u8,
    pub scroll_error: *const u8,
    pub quickfix_min_error: unsafe extern "C" fn() -> *const u8,
    pub quickfix_max_error: unsafe extern "C" fn() -> *const u8,
    pub lines_index: i32,
    pub columns_index: i32,
    pub pumblend_index: i32,
    pub scrolljump_index: i32,
    pub scroll_index: i32,
    pub min_columns: i32,
    pub format_minimum: unsafe extern "C" fn(*mut u8, usize, bool, i32),

    pub keys: *const crate::keycodes::KeyHost,
    pub zero_key: i32,
    pub wild_character: *mut i64,
    pub wild_character_mapping: *mut i64,
    pub number_required_error: unsafe extern "C" fn() -> *const u8,
    pub option_set_value: unsafe extern "C" fn(i32, OptionValue, i32) -> *const u8,
    pub option_name: usize,
    pub option_set_callback: usize,
    pub option_context: usize,
    pub option_scope_indices: usize,
    pub buffer_syntax_option: usize,
    pub buffer_filetype: usize,
    pub buffer_formatlist: usize,
    pub buffer_flags: usize,
    pub buffer_script_contexts: usize,
    pub window_script_contexts: usize,
    pub window_all_script_contexts: usize,
    pub window_winbar: usize,
    pub mouse_option: *mut *mut u8,
    pub formatlist_global: *mut *mut u8,
    pub winbar_global: *mut *mut u8,
    pub secure_error: *const u8,
    pub unknown_option_error: *const u8,
    pub current_context: *const OptionContext,
    pub syntax_recursion: *mut i32,
    pub syn_set_flag: i32,
    pub max_column: i32,
    pub syntax_event: i32,
    pub optionset_event: i32,
    pub option_type_var: i32,
    pub option_old_var: i32,
    pub option_new_var: i32,
    pub option_command_var: i32,
    pub option_old_local_var: i32,
    pub option_old_global_var: i32,
    pub set_value_error: *mut u8,
    pub set_direct_error: *mut u8,
    pub set_tty_error: *mut u8,
    pub translate: unsafe extern "C" fn(*const u8) -> *const u8,
    pub format_type_error: unsafe extern "C" fn(*mut u8, usize, *const u8, i32, i32, *const u8),
    pub sourcing_line: unsafe extern "C" fn() -> i32,
    pub lua_set_context: unsafe extern "C" fn(*mut OptionContext),
    pub autocommands: unsafe extern "C" fn(i32, *mut u8, *mut u8, bool, *mut c_void) -> bool,
    pub filetype_autocommands: unsafe extern "C" fn(*mut c_void, bool) -> bool,
    pub source_runtime: unsafe extern "C" fn(*mut u8),
    pub option_as_tv: unsafe extern "C" fn(OptionValue, bool) -> crate::value::Value,
    pub get_vim_string: unsafe extern "C" fn(i32) -> *mut u8,
    pub set_vim_value: unsafe extern "C" fn(i32, *mut crate::value::Value),
    pub set_vim_string: unsafe extern "C" fn(i32, *const u8, isize),
    pub reset_option_vars: unsafe extern "C" fn(),
    pub ui_option_set: unsafe extern "C" fn(OptionString, crate::decoration::ApiObject),

    pub is_tty: unsafe extern "C" fn(*const u8) -> bool,
    pub format_unknown_option: unsafe extern "C" fn(*mut u8, usize, *const u8),
    pub error_message: unsafe extern "C" fn(*const u8),
    pub window_copy_fields: *const OptionCopyField,
    pub window_copy_count: usize,
    pub window_string_fields: *const usize,
    pub window_string_count: usize,
    pub window_option_diff_saved: usize,
    pub quickfix_history: *mut i64,
    pub environment_value: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub full_filename: unsafe extern "C" fn(*const u8, bool) -> *mut u8,
    pub set_environment: unsafe extern "C" fn(*const u8, *const u8, i32) -> i32,
    pub resize_quickfix: unsafe extern "C" fn(i32),
    pub resize_location: unsafe extern "C" fn(*mut c_void, i32),
    pub eval_expression: unsafe extern "C" fn(*mut u8) -> *mut crate::value::Value,
    pub callback_free: unsafe extern "C" fn(*mut crate::value::Callback),
    pub callback_from_value:
        unsafe extern "C" fn(*mut crate::value::Callback, *const crate::value::Value) -> bool,
    pub screen_lines: *mut i64,
    pub screen_columns: *mut i64,
    pub scroll_jump: *mut i64,
    pub undo_file: *const i32,
    pub buffer_undo_file: usize,
    pub window_index: i32,
    pub status_height: i32,
    pub updating_screen: *const bool,

    pub screen_resize: unsafe extern "C" fn(i32, i32),
    pub check_screen_size: unsafe extern "C" fn(),
    pub undo_hash: unsafe extern "C" fn(*mut c_void, *mut u8),
    pub read_undo: unsafe extern "C" fn(*mut u8, *const u8, *const u8),
    pub option_shortname: usize,
    pub arena_dict: unsafe extern "C" fn(*mut c_void, usize) -> crate::decoration::ApiDict,
    pub invalid_option_name: unsafe extern "C" fn(*mut crate::decoration::ApiError, *const u8),
    pub completion_state: unsafe extern "C" fn() -> *const OptionCompletionState,
    pub option_expand_callback: usize,
    pub expand_line: usize,
    pub escape_characters: *const *mut u8,
    pub arabic_shape: *const i32,
    pub terminal_bidi: *const i32,
    pub short_message: *const *mut u8,
    pub short_message_abbreviations: *const u8,
    pub escape_remove: unsafe extern "C" fn(*const u8) -> bool,
    pub grapheme_break: crate::grapheme::Break,
    pub string_allocate: crate::text::Alloc,
    pub trans_character: unsafe extern "C" fn(i32) -> *mut u8,
    pub replace_home: unsafe extern "C" fn(*const u8, *mut u8, usize),
    pub expand_context: usize,
    pub expand_shell: usize,
    pub wildoption_flags: *const u32,
    pub wildoption_fuzzy: u32,
    pub fuzzy_blocked_contexts: *const i32,
    pub fuzzy_blocked_count: usize,
    pub completion_contexts: *const i32,
    pub completion_commands: *const i32,
    pub completion_selectors: unsafe extern "C" fn(i32) -> *mut i32,
    pub menu_separator: unsafe extern "C" fn(*const u8) -> bool,
    pub shell_csh: unsafe extern "C" fn() -> i32,
    pub filename_tail: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub regex: *const crate::regex::RegexHost,
    pub expand_backslash: usize,
    pub expand_files: usize,
    pub expand_file_count: usize,
    pub expand_original: usize,
    pub free_wild: unsafe extern "C" fn(i32, *mut *mut u8),
    pub file_ignore_case: *const i32,
    pub wildmode_beep: unsafe extern "C" fn(),
    pub mbyte: *const crate::value::mbyte::MbyteHost,
    pub option_context_prepare: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub option_context_restore: unsafe extern "C" fn(*mut c_void),
    pub option_api_error: unsafe extern "C" fn(*mut crate::decoration::ApiError, *const u8),
    pub terminal_colors: *const i32,
    pub compile_spell_cap: unsafe extern "C" fn(*mut c_void) -> *const u8,
    pub arabic_window: usize,
    pub rightleft_window: usize,
    pub delete_combine: *mut i32,
    pub keymap_index: i32,
    pub arabic_warning: unsafe extern "C" fn(),
    pub dependent_fields: unsafe extern "C" fn(i32) -> *const DependentOptionField,
    pub dependent_indices: unsafe extern "C" fn(i32) -> *mut i32,
    pub binary_global: *mut i32,
    pub paste_globals: *const *mut i32,
    pub paste_strings: unsafe extern "C" fn(i32) -> *mut *mut u8,
    pub buffer_soft_tabstop_saved: usize,
    pub cmdline: unsafe extern "C" fn() -> *mut c_void,
    pub cmdline_new_position: unsafe extern "C" fn() -> *mut i32,
    pub cmdline_offsets: *const usize,
    pub cmdline_color_vector: usize,
    pub command_mode: i32,
    pub cmdline_stars: *const i32,
    pub cmdline_silent: *const bool,
    pub cmdline_window_type: *const i32,
    pub cmdline_window_level: *const i32,
    pub text_lock: *const i32,
    pub all_buffer_lock: *const i32,
    pub buffer_read_lock: usize,
    pub expression_map_locked: unsafe extern "C" fn() -> bool,
    pub locked_buffer_error: *const u8,
    pub locked_all_buffer_error: *const u8,
    pub key_typed: *const bool,
    pub exmode_active: *const bool,
    pub message_lines_left: *mut i32,
    pub message_no_more: *mut bool,
    pub skip_redraw: *mut bool,
    pub cmdline_redrawing: *mut bool,
    pub cmdline_was_drawn: *mut bool,
    pub message_goto: unsafe extern "C" fn(i32, i32),
    pub message_clear: unsafe extern "C" fn(),
    pub message_restart_cmdline: unsafe extern "C" fn(),
    pub message_character: unsafe extern "C" fn(i32),
    pub message_text: unsafe extern "C" fn(*const u8, i32, i32, bool) -> i32,
    pub commandline_ui: unsafe extern "C" fn() -> bool,
    pub commandline_ui_position: unsafe extern "C" fn(i32, i32),
    pub stuff_character: unsafe extern "C" fn(i32),
    pub cursor_shape: unsafe extern "C" fn(),
    pub empty_message: unsafe extern "C" fn(),
    pub set_completion_context: unsafe extern "C" fn(*mut c_void),
    pub completion_type_string: unsafe extern "C" fn(i32, *const u8) -> *mut u8,
    pub expand_argument: usize,
    pub expand_unsuccessful: i32,
    pub unicode_width_options: unsafe extern "C" fn() -> crate::unicode::WidthOptions,
    pub unicode_property: crate::unicode::Property,
    pub expand_prefix: usize,
    pub option_completion_variables: *const *const c_void,
    pub option_silent: *mut bool,
    pub option_info_message: *mut bool,
    pub option_verbose: *const i64,
    pub option_trailing_error: *const u8,
    pub option_list_kind: unsafe extern "C" fn(),
    pub option_title: unsafe extern "C" fn(i32),
    pub message_advance: unsafe extern "C" fn(i32),
    pub last_set_message: unsafe extern "C" fn(OptionContext),
    pub options_default: unsafe extern "C" fn(i32),
    pub format_option_error: unsafe extern "C" fn(*mut u8, usize, *const u8) -> i32,
    pub ex_command_index: usize,
    pub ex_force: usize,
    pub setlocal_command: i32,
    pub setglobal_command: i32,
    pub terminal_names: unsafe extern "C" fn(i32) -> *mut *mut u8,
    pub fuzzy_string_match: unsafe extern "C" fn(*mut u8, *const u8) -> i32,
    pub fuzzy_string_convert:
        unsafe extern "C" fn(*mut crate::completion::FuzzyString, *mut *mut *mut u8, i32, bool),
    pub menu_names: OptionGetter,
    pub reset_highlight_expansion: unsafe extern "C" fn(),
    pub completion_runtime: unsafe extern "C" fn() -> *const CompletionRuntime,
    pub expand_selected: usize,
    pub expand_pattern_length: usize,
    pub expand_search_direction: usize,
    pub expand_column: usize,
    pub wildmenu_enabled: *const i32,
    pub wild_ignore_case: *const i32,
    pub popup_height: unsafe extern "C" fn() -> i32,
    pub popup_clear: unsafe extern "C" fn(),
    pub popup_display: unsafe extern "C" fn(*mut PopupItem, i32, i32, bool, i32),
    pub popup_undisplay: unsafe extern "C" fn(bool),
    pub popup_visible: unsafe extern "C" fn() -> bool,
    pub completion_use_popup: unsafe extern "C" fn(bool) -> bool,
    pub completion_match_suffix: unsafe extern "C" fn(*mut u8) -> bool,
    pub completion_no_match: unsafe extern "C" fn(*const u8),
    pub completion_too_many: *const u8,
    pub completion_beep_flush: unsafe extern "C" fn(),
    pub completion_expression_context: unsafe extern "C" fn(*mut c_void, *const u8, i32),
    pub completion_wildcard_context:
        unsafe extern "C" fn(*mut c_void, *const u8, bool, *mut c_void, *mut i32),
    pub completion_add_star: unsafe extern "C" fn(*mut u8, usize, i32) -> *mut u8,
    pub wildmenu_showing: *mut i32,
    pub wildmenu_saved_status: *mut i32,
    pub wildmenu_saved_height: *const i32,
    pub menu_key_enter: i32,
    pub match_user: unsafe extern "C" fn(*mut u8) -> i32,
    pub bang_command: i32,
    pub terminal_command: i32,
    pub star_literal_contexts: *const i32,
    pub star_literal_count: usize,
    pub screen: *const crate::screen::ScreenHost,
    pub no_search_highlight: unsafe extern "C" fn(bool),
    pub expand_script_context: usize,
    pub call_user_string: crate::completion::UserExpand,
    pub call_user_list: crate::completion::UserExpand,
    pub call_user_lua: unsafe extern "C" fn(*mut c_void, *mut crate::value::Value),
    pub prompt_generation: unsafe extern "C" fn() -> u32,
    pub lua_completion_names: unsafe extern "C" fn(
        i32,
        *const u8,
        *mut crate::decoration::ApiError,
    ) -> crate::decoration::ApiObject,
    pub free_api_object: unsafe extern "C" fn(crate::decoration::ApiObject),
    pub completion_syntax: *const crate::syntax::SyntaxHost,
    pub completion_skip_vimgrep: unsafe extern "C" fn(*mut u8, *mut *mut u8, *mut i32) -> *mut u8,
    pub completion_next_command: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub completion_find_context: i32,
    pub completion_find_files: unsafe extern "C" fn(*mut u8, *mut *mut *mut u8, *mut i32) -> i32,
    pub completion_wildcards_eval:
        unsafe extern "C" fn(*mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32,
    pub completion_initialize: unsafe extern "C" fn(*mut c_void),
    pub completion_current_line: unsafe extern "C" fn(i32) -> *mut u8,
    pub completion_word_end: unsafe extern "C" fn(*mut u8) -> *mut u8,
    pub completion_exact_text: u32,
    pub completion_error_off: *mut i32,
    pub completion_message_silent: *mut i32,
    pub completion_ignore_case: *const i32,
    pub completion_smart_case: *const i32,
    pub completion_search: *const crate::search::patterns::SearchHost,
    pub completion_free_regex: unsafe extern "C" fn(*mut crate::regex::Prog),
    pub completion_generics:
        unsafe extern "C" fn(*mut usize) -> *const crate::completion::GenericCompletion,
    pub completion_special_contexts: *const i32,
    pub completion_help_tags:
        unsafe extern "C" fn(*const u8, *mut i32, *mut *mut *mut u8, bool) -> i32,
    pub completion_cleanup_help: unsafe extern "C" fn(i32, *mut *mut u8),
    pub completion_tags: unsafe extern "C" fn(bool, *mut u8, *mut i32, *mut *mut *mut u8) -> i32,
    pub completion_runtime_dir:
        unsafe extern "C" fn(*mut u8, i32, *mut i32, *mut *mut *mut u8, *mut *mut u8) -> i32,
    pub completion_packadd: unsafe extern "C" fn(*mut u8, *mut i32, *mut *mut *mut u8) -> i32,
    pub completion_runtime_command:
        unsafe extern "C" fn(*mut u8, *mut i32, *mut *mut *mut u8) -> i32,
    pub completion_lua_matches: unsafe extern "C" fn(*mut i32, *mut *mut *mut u8) -> i32,
    pub completion_mappings:
        unsafe extern "C" fn(*mut u8, *mut crate::regex::Match, *mut i32, *mut *mut *mut u8) -> i32,
    pub completion_argopt: unsafe extern "C" fn(
        *mut u8,
        *mut c_void,
        *mut crate::regex::Match,
        *mut *mut *mut u8,
        *mut i32,
    ) -> i32,
    pub completion_search_origin: unsafe extern "C" fn() -> *const crate::value::mbyte::Position,
    pub completion_search_last: *const i32,
    pub completion_line_count: usize,
    pub completion_interrupt: *mut bool,
    pub completion_character_available: unsafe extern "C" fn() -> bool,
    pub completion_peek_character: unsafe extern "C" fn() -> i32,
    pub completion_wildcards:
        unsafe extern "C" fn(i32, *mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32,
    pub completion_hash_insert: unsafe extern "C" fn(
        *mut crate::hashtab::HashTable,
        *mut crate::hashtab::HashItem,
        *mut u8,
        usize,
    ),
    pub cmdline_clear_eos: unsafe extern "C" fn(),
    pub cmdline_message_check: unsafe extern "C" fn(),
    pub cmdline_paste_mode: *const i32,
    pub cmdline_no_abbreviation: *const bool,
    pub cmdline_check_abbreviation: unsafe extern "C" fn(i32, *mut u8, i32, i32) -> bool,
    pub cmdline_wildmode: *const *mut u8,
    pub cmdline_wildmode_flags: *mut u8,
    pub cmdline_wildmode_values: *const u8,
    pub cmdline_special_ui: unsafe extern "C" fn(i32, bool, i32),
    pub cmdline_prompt_text: unsafe extern "C" fn(*const u8, i32, bool),
    pub completion_command_ids: *const i32,
    pub completion_ex_command: usize,
    pub completion_command_lookup: unsafe extern "C" fn(*const u8, usize) -> i32,
    pub completion_user_command:
        unsafe extern "C" fn(*mut c_void, *mut u8, *mut i32, *mut c_void, *mut i32) -> *mut u8,
    pub completion_display_text: unsafe extern "C" fn(*const u8, i32, bool) -> i32,
    pub completion_display_long: unsafe extern "C" fn(*const u8, i32),
    pub completion_display_plain: unsafe extern "C" fn(*const u8),
    pub completion_directory_highlight: i32,
    pub completion_title_highlight: i32,
    pub completion_environment_save: unsafe extern "C" fn(*mut u8, bool) -> *mut u8,
    pub completion_halve_backslash: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub completion_is_directory: unsafe extern "C" fn(*const u8) -> bool,
    pub completion_home_display: unsafe extern "C" fn(*const u8, *mut u8, usize),
    pub completion_text_width: unsafe extern "C" fn(*const u8) -> i32,
    pub completion_message_didany: *mut bool,
    pub completion_ui_flush: unsafe extern "C" fn(),
    pub completion_message_kind: unsafe extern "C" fn(*const u8),
    pub completion_lua_pattern: unsafe extern "C" fn(*mut c_void),
    pub cmdline_edit_key: unsafe extern "C" fn() -> *mut i32,
    pub cmdline_edit_option: *const *mut u8,
    pub cmdline_printable: unsafe extern "C" fn(i32) -> bool,
    pub search_parse_initialize: unsafe extern "C" fn(*mut c_void, *mut u8),
    pub search_parse_modifiers:
        unsafe extern "C" fn(*mut c_void, *mut *const u8, *mut c_void, bool) -> i32,
    pub search_skip_range: unsafe extern "C" fn(*const u8, *mut i32) -> *mut u8,
    pub search_parse_address: unsafe extern "C" fn(*mut c_void, *mut *const u8, bool) -> i32,
    pub search_address_offsets: *const usize,
    pub search_incstate_offsets: unsafe extern "C" fn() -> *const usize,
    pub search_incremental: *const i32,
    pub search_match_lines: *const i32,
    pub search_match_end: *const i32,

    pub search_view_offsets: unsafe extern "C" fn() -> *const usize,
    pub search_highlight_match: *mut bool,
    pub search_highlight_option: *const i32,
    pub search_highlight_disabled: *const bool,
    pub search_time_limit: unsafe extern "C" fn(i64) -> u64,
    pub search_busy_start: unsafe extern "C" fn(),
    pub search_busy_stop: unsafe extern "C" fn(),

    pub search_valid_cursor: usize,
    pub search_message_start: unsafe extern "C" fn(),

    pub completion_expression: *const crate::value::expression::ExpressionHost,
    pub completion_type_context: unsafe extern "C" fn(*const u8) -> i32,
    pub completion_type_error: unsafe extern "C" fn(*const u8),
    pub completion_menu_context:
        unsafe extern "C" fn(*mut c_void, *const u8, *mut u8, bool) -> *mut u8,
    pub completion_sign_context: unsafe extern "C" fn(*mut c_void, *mut u8),
    pub completion_runtime_context: unsafe extern "C" fn(*mut c_void, *const u8),
    pub completion_sign_type: i32,
    pub completion_original_line: unsafe extern "C" fn() -> *mut u8,
    pub script_getline: usize,
    pub script_skip: usize,
    pub script_heredoc: unsafe extern "C" fn(*mut c_void, *mut u8, bool) -> *mut crate::value::List,
    pub cmdline_trigger_key: *const u8,
    pub cmdline_insert_typeahead: unsafe extern "C" fn(*mut u8, i32, i32, bool, bool) -> i32,
    pub cmdline_remap_none: i32,
    pub buffer_equal_program: usize,
    pub buffer_find_function: usize,
    pub equal_program_global: *const *mut u8,
    pub find_function_global: *const *mut u8,
    pub option_write_header:
        unsafe extern "C" fn(*mut c_void, i32, *const u8, *const u8, *const u8) -> i32,
    pub option_write_number: unsafe extern "C" fn(*mut c_void, i64) -> i32,
    pub option_write_text: unsafe extern "C" fn(*mut c_void, *const u8) -> i32,
    pub option_write_eol: unsafe extern "C" fn(*mut c_void) -> i32,
    pub option_write_line: unsafe extern "C" fn(*mut c_void, *mut u8) -> i32,
    pub option_write_escaped: unsafe extern "C" fn(*mut c_void, *const u8, i32) -> i32,
    pub option_guard_indices: *const i32,
    pub option_fold_fields: *const OptionFoldField,
    pub buffer_copy_operations: unsafe extern "C" fn(*mut usize) -> *const BufferOptionOperation,
    pub buffer_copy_callback: unsafe extern "C" fn(i32, *mut c_void),
    pub buffer_context_bytes: usize,
    pub buffer_encoding: usize,
    pub buffer_hidden: usize,
    pub fileformat_global: *const *mut u8,
    pub buffer_swap_context: usize,
    pub buffer_swap_flags: *const i32,
    pub buffer_no_swap: i32,
    pub buffer_tabstop_global: *const i64,
    pub buffer_tabstop_value: usize,
    pub variable_tabstops_global: *const *mut u8,
    pub modifiable_global: *const i32,
    pub buffer_help_contexts: *const usize,
    pub buffer_help_indices: *const i32,
    pub buffer_keyword_option: usize,
    pub command_state_offsets: unsafe extern "C" fn() -> *const usize,
    pub command_safe_state: unsafe extern "C" fn(bool),
    pub command_normal_busy: *const i32,
    pub command_stuff_empty: unsafe extern "C" fn() -> bool,
    pub command_typeahead_length: *const i32,
    pub command_redirect_off: *mut bool,
    pub command_quit_more: *mut bool,
    pub command_did_error: *mut i32,
    pub command_wild_key: i32,
    pub command_language_mapping: unsafe extern "C" fn(*const u8, i32, bool) -> bool,
    pub command_mouse_release_keys: *const i32,
    pub command_cursor_event: i32,
    pub command_changed_event: i32,
    pub command_has_event: unsafe extern "C" fn(i32) -> bool,
    pub command_preview_option: *const *mut u8,
    pub command_peek_any: unsafe extern "C" fn() -> i32,
    pub command_evaluator: *const crate::value::expression::evaluator::EvaluatorHost,
    pub command_try_enter: unsafe extern "C" fn(*mut c_void),
    pub command_try_leave: unsafe extern "C" fn(*mut c_void, *mut crate::decoration::ApiError),
    pub command_clear_error: unsafe extern "C" fn(*mut crate::decoration::ApiError),
    pub command_error_highlight: i32,
    pub preview_undo_fields: unsafe extern "C" fn() -> *const usize,
    pub cmdline_arena_array:
        unsafe extern "C" fn(*mut crate::ui::Arena, usize) -> crate::decoration::ApiArray,
    pub cmdline_arena_alloc: unsafe extern "C" fn(*mut crate::ui::Arena, usize, bool) -> *mut u8,
    pub cmdline_arena_finish: unsafe extern "C" fn(*mut crate::ui::Arena) -> *mut c_void,
    pub cmdline_arena_free: unsafe extern "C" fn(*mut c_void),
    pub cmdline_show_event: unsafe extern "C" fn(
        crate::decoration::ApiArray,
        i64,
        crate::decoration::ApiString,
        crate::decoration::ApiString,
        i64,
        i64,
        i64,
    ),
    pub cmdline_valid_register: unsafe extern "C" fn(i32, bool) -> bool,
    pub cmdline_special_register: unsafe extern "C" fn(i32, *mut *mut u8, *mut bool, bool) -> bool,
    pub cmdline_register_paste: unsafe extern "C" fn(i32, bool, bool) -> bool,
    pub cmdline_paste_breakcheck: unsafe extern "C" fn(),
    pub cmdline_word_character: unsafe extern "C" fn(i32) -> bool,
    pub cmdline_compare_insensitive: unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
    pub cmdline_history_length: unsafe extern "C" fn() -> i32,
    pub cmdline_history_index: unsafe extern "C" fn(i32) -> *mut i32,
    pub cmdline_history_entries: unsafe extern "C" fn(i32) -> *mut c_void,
    pub cmdline_history_layout: *const usize,
    pub cmdline_history_keys: *const i32,
    pub cmdline_no_mapping: *mut i32,
    pub cmdline_allow_keys: *mut i32,
    pub cmdline_plain_character: unsafe extern "C" fn() -> i32,
    pub cmdline_unget_character: unsafe extern "C" fn(i32),
    pub cmdline_expression_register: unsafe extern "C" fn() -> i32,
    pub cmdline_expression_line: unsafe extern "C" fn() -> *mut u8,
    pub cmdline_aborting: unsafe extern "C" fn() -> bool,
    pub cmdline_error_displayed: *mut bool,
    pub cmdline_delete_keys: *const i32,
    pub cmdline_word_class: unsafe extern "C" fn(*const u8) -> i32,
    pub completion_command_context: i32,
    pub completion_presearch_offset: usize,
    pub completion_original_slot: unsafe extern "C" fn() -> *mut *mut u8,
    pub completion_external_wildmenu: unsafe extern "C" fn() -> bool,
    pub cmdline_popup_check_clear: unsafe extern "C" fn(),
    pub cmdpreview_buffer_number: unsafe extern "C" fn() -> *mut i32,
    pub cmdpreview_create_buffer:
        unsafe extern "C" fn(bool, bool, *mut crate::decoration::ApiError) -> i64,
    pub cmdpreview_prepare_buffer: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub cmdpreview_restore_buffer: unsafe extern "C" fn(*mut c_void),
    pub cmdpreview_rename_buffer: unsafe extern "C" fn(*const u8) -> i32,
    pub cmdpreview_buffer_handle: usize,
    pub cmdpreview_textwidth: usize,
    pub cmdpreview_height: *const i64,
    pub cmdpreview_fold_enabled: usize,
    pub cmdpreview_enter_flags: i32,
    pub cmdpreview_goto_buffer: i32,
    pub cmdpreview_first_buffer: i32,
    pub cmdpreview_state_layout: unsafe extern "C" fn() -> *const usize,
    pub cmdpreview_modifiers: *mut c_void,
    pub cmdpreview_save_search: unsafe extern "C" fn(),
    pub cmdpreview_restore_search: unsafe extern "C" fn(),
    pub cmdpreview_clear_undo: unsafe extern "C" fn(*mut c_void),
    pub cmdpreview_no_swap: i32,
    pub cmdpreview_namespace: unsafe extern "C" fn() -> i32,
    pub cmdpreview_clear_marks: unsafe extern "C" fn(*mut c_void, u32, i32, i32, i32, i32) -> bool,
    pub cmdpreview_undo_forget: unsafe extern "C" fn(i32, bool) -> bool,
    pub cmdpreview_free_blocks: unsafe extern "C" fn(*mut c_void),
    pub cmdpreview_undo_next: usize,
    pub cmdpreview_parse:
        unsafe extern "C" fn(*mut *mut u8, *mut c_void, *mut c_void, *mut *const u8) -> bool,
    pub cmdpreview_execute: unsafe extern "C" fn(*mut c_void, *mut c_void, bool) -> i32,
    pub cmdpreview_undo_modifiers: unsafe extern "C" fn(*mut c_void),
    pub cmdpreview_dispatch_layout: unsafe extern "C" fn() -> *const usize,
    pub cmdpreview_errors_off: *mut i32,
    pub cmdpreview_errors_silent: *mut i32,
    pub cmdpreview_block_events: unsafe extern "C" fn(),
    pub cmdpreview_unblock_events: unsafe extern "C" fn(),
    pub cmdpreview_option_index: i32,
    pub cmdpreview_namespace_slot: unsafe extern "C" fn() -> *mut i32,
    pub cmdpreview_create_namespace: unsafe extern "C" fn(crate::decoration::ApiString) -> i64,
    pub cmdpreview_preview_flag: u32,
    pub cmdpreview_range_flag: u32,
    pub cmdline_structure_size: usize,
    pub cmdline_prompt_sequence: unsafe extern "C" fn() -> *mut u32,
    pub cmdline_block: unsafe extern "C" fn() -> *mut crate::decoration::ApiArray,
    pub cmdline_block_append_event: unsafe extern "C" fn(crate::decoration::ApiArray),
    pub cmdline_block_show_event: unsafe extern "C" fn(crate::decoration::ApiArray),
    pub cmdline_expression_parser_init: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void),
    pub cmdline_expression_parse:
        unsafe extern "C" fn(*mut c_void, i32) -> crate::completion::CommandExprAst,
    pub cmdline_expression_ast_free: unsafe extern "C" fn(crate::completion::CommandExprAst),
    pub cmdline_expression_parser_destroy: unsafe extern "C" fn(*mut c_void),
    pub cmdline_colored_vector: usize,
    pub cmdline_expression_flags: i32,
    pub cmdline_color_previous_prompt: unsafe extern "C" fn() -> *mut u32,
    pub cmdline_color_previous_errors: unsafe extern "C" fn() -> *mut i32,
    pub cmdline_color_interrupted: unsafe extern "C" fn() -> *mut bool,
    pub cmdline_color_cache_prompt: usize,
    pub cmdline_color_cache_text: usize,
    pub cmdline_color_error_limit: unsafe extern "C" fn() -> i32,
    pub cmdline_color_global_dictionary: unsafe extern "C" fn() -> *mut crate::value::Dict,
    pub cmdline_color_utf8_lengths: *const u8,
    pub cmdline_color_error: unsafe extern "C" fn(i32, i32, i64, i64, i64, i32, *const u8),
    pub cmdline_last_pattern: unsafe extern "C" fn() -> *mut u8,
    pub cmdline_last_pattern_length: unsafe extern "C" fn() -> usize,
    pub cmdline_position_increase: unsafe extern "C" fn(*mut crate::value::mbyte::Position) -> i32,
    pub cmdline_position_decrease: unsafe extern "C" fn(*mut crate::value::mbyte::Position) -> i32,
    pub cmdline_error_beep: unsafe extern "C" fn(),
    pub completion_argument_flags: *const u32,
    pub completion_argument_commands: *const i32,
    pub completion_ex_argument_flags: usize,
    pub completion_is_user_command: unsafe extern "C" fn(i32) -> bool,
    pub completion_command_flags: unsafe extern "C" fn(i32) -> u32,
    pub completion_skip_command_arg: unsafe extern "C" fn(*mut u8, bool) -> *mut u8,
    pub completion_status: *const crate::statusline::StatusHost,
    pub completion_first_match: unsafe extern "C" fn() -> *mut i32,
    pub completion_max_character_bytes: usize,
    pub completion_translate_byte: unsafe extern "C" fn(i32) -> *mut u8,
    pub completion_message_scroll_up: unsafe extern "C" fn(bool, bool),
    pub completion_message_grid_view: *mut c_void,
    pub completion_default_grid_view: *mut c_void,
    pub completion_grid_puts: unsafe extern "C" fn(i32, *const u8, i32, i32) -> i32,
    pub completion_selected_highlight: i32,
    pub cmdline_register_executing: *const bool,
    pub cmdline_get_character: unsafe extern "C" fn() -> i32,
    pub cmdline_parse_completion:
        unsafe extern "C" fn(*const u8, i32, *mut i32, *mut u32, *mut *mut u8) -> i32,
    pub cmdline_echo_highlight: unsafe extern "C" fn() -> i32,
    pub cmdline_message_puts_len: unsafe extern "C" fn(*const u8, isize, i32, bool),
    pub cmdline_message_didout: *mut bool,
    pub cmdline_stuff_read_buffer: unsafe extern "C" fn(*const u8),
    pub cmdline_input_options_error: *const u8,
    pub completion_scripts: *const crate::garray::GArray,
    pub completion_script_name_offset: usize,
    pub completion_context_rules: *const crate::completion::CommandContextRule,
    pub completion_context_rule_count: usize,
    pub completion_context_user_commands: *const i32,
    pub completion_tagfile_flag: u32,
    pub completion_autocmd_context: unsafe extern "C" fn(*mut c_void, *mut u8, bool) -> *mut u8,
    pub completion_user_context: unsafe extern "C" fn(*mut c_void, *const u8) -> *const u8,
    pub completion_user_argument_context:
        unsafe extern "C" fn(*const u8, *const u8, u32, i32, *mut c_void, bool) -> *const u8,
    pub completion_map_context:
        unsafe extern "C" fn(*mut c_void, *mut u8, *mut u8, bool, bool, bool, i32) -> *mut u8,
    pub completion_profile_context: unsafe extern "C" fn(*mut c_void, *const u8),
    pub cmdline_execute_keys: *const i32,
    pub cmdline_execute_layout: unsafe extern "C" fn() -> *const usize,
    pub cmdline_key_stuffed: *const i32,
    pub cmdline_global_busy: *const i32,
    pub cmdline_popup_finish: *const bool,
    pub cmdline_handle_event: unsafe extern "C" fn(),
    pub cmdline_execute_command: unsafe extern "C" fn(),
    pub cmdline_execute_lua: unsafe extern "C" fn(bool, bool) -> bool,
    pub cmdline_init_search: unsafe extern "C" fn(*mut c_void),
    pub cmdline_leave_pre: unsafe extern "C" fn(i32, i32),
    pub cmdline_digraph: unsafe extern "C" fn(i32) -> i32,
    pub cmdline_abbreviation_offset: i32,
    pub cmdline_escape_option: u8,
    pub cmdline_rtl: *const bool,
    pub cmdline_key_rules: *const crate::completion::CommandKeyRule,
    pub cmdline_key_rule_count: usize,
    pub cmdline_modifier_mask: *mut i32,
    pub cmdline_mode_changed: unsafe extern "C" fn(),
    pub cmdline_clipboard_provider: unsafe extern "C" fn() -> bool,
    pub cmdline_literal: unsafe extern "C" fn(bool) -> i32,
    pub cmdline_get_digraph: unsafe extern "C" fn(bool) -> i32,
    pub cmdline_composing_first: unsafe extern "C" fn(i32) -> bool,
    pub cmdline_allow_reverse: *const i32,
    pub cmdline_level: unsafe extern "C" fn() -> *mut i32,
    pub cmdline_enter_layout: unsafe extern "C" fn() -> *const usize,
    pub cmdline_recursion_error: *const u8,
    pub cmdline_grid_validate: unsafe extern "C" fn(),
    pub cmdline_text_start: unsafe extern "C" fn(),
    pub cmdline_text_end: unsafe extern "C" fn(),
    pub cmdline_history_initialize: unsafe extern "C" fn(),
    pub cmdline_history_type: unsafe extern "C" fn(i32) -> i32,
    pub cmdline_history_add: unsafe extern "C" fn(i32, *const u8, usize, bool, i32),
    pub cmdline_enter_constants: *const i32,
    pub cmdline_enter_event: i32,
    pub cmdline_leave_event: i32,
    pub cmdline_set_variable_character: unsafe extern "C" fn(i32),
    pub cmdline_state_enter: unsafe extern "C" fn(*mut c_void),
    pub cmdline_last_command: *mut *mut u8,
    pub cmdline_tabline: *const *mut u8,
    pub cmdline_ui_hide: unsafe extern "C" fn(bool),
    pub cmdline_shell_backslashes: bool,
    pub cmdwin_height: *const i64,

    pub cmdwin_hide_popup: unsafe extern "C" fn(bool),
    pub cmdwin_constants: *const i32,
    pub cmdwin_add_mapping: unsafe extern "C" fn(*const u8, *const u8, i32, bool),
    pub cmdwin_append_line: unsafe extern "C" fn(i32, *mut u8, i32, bool) -> i32,
    pub cmdwin_replace_line: unsafe extern "C" fn(i32, *mut u8, bool) -> i32,
    pub cmdwin_trigger_event: unsafe extern "C" fn(i32, bool),
    pub cmdwin_save_batch: unsafe extern "C" fn() -> i32,
    pub cmdwin_restore_batch: unsafe extern "C" fn(i32),
    pub cmdwin_normal_enter: unsafe extern "C" fn(bool, bool),
    pub cmdwin_changed_error: unsafe extern "C" fn() -> *const u8,
    pub cmdline_no_script_id: i32,
    pub table: *const lifecycle::LifecycleHost,
}

pub(crate) unsafe fn field<T>(object: *mut c_void, offset: usize) -> *mut T {
    unsafe { object.cast::<u8>().add(offset).cast() }
}
pub(crate) unsafe fn load<T: Copy>(object: *mut c_void, offset: usize) -> T {
    unsafe { field::<T>(object, offset).read() }
}
pub(crate) unsafe fn bytes<'a>(value: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(value.cast()).to_bytes() }
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native arguments and host storage obey the original option contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)* host:*const OptionHost) -> $ret {
            unsafe { let $h = &*host; $body }
        }
    };
}

export!(reovim_illegal_char, (buffer:*mut u8, capacity:usize, character:i32) -> *mut u8, h, {
    if buffer.is_null() { return h.empty; }
    (h.format_illegal)(buffer, capacity, character);
    buffer
});
export!(reovim_illegal_char_after_chr, (buffer:*mut u8, capacity:usize, character:i32) -> *mut u8, h, {
    if buffer.is_null() { return h.empty; }
    (h.format_after)(buffer, capacity, character);
    buffer
});
export!(reovim_field_value_err, (buffer:*mut u8, capacity:usize, format:*const u8, name:*const u8) -> *mut u8, h, {
    if buffer.is_null() { return h.empty; }
    (h.format_field)(buffer, capacity, format, name);
    buffer
});

unsafe fn string_flags(
    value: *const u8,
    values: *const *const u8,
    output: *mut u32,
    list: bool,
) -> i32 {
    unsafe {
        let mut remaining = bytes(value);
        let iterate_empty = remaining.is_empty() && !list;
        let mut flags = 0;
        while !remaining.is_empty() || iterate_empty {
            let mut index = 0;
            loop {
                let entry = *values.add(index);
                if entry.is_null() {
                    return 0;
                }
                let expected = bytes(entry);
                if remaining.starts_with(expected) {
                    let separator = remaining.get(expected.len()).copied().unwrap_or(0);
                    if separator == 0 || (list && separator == b',') {
                        remaining = &remaining[expected.len() + usize::from(separator == b',')..];
                        debug_assert!(index < 32);
                        flags |= 1u32 << index;
                        break;
                    }
                }
                index += 1;
            }
            if iterate_empty {
                break;
            }
        }
        if !output.is_null() {
            *output = flags;
        }
        1
    }
}
export!(reovim_opt_strings_flags, (value:*const u8, values:*const *const u8, output:*mut u32, list:bool) -> i32, _h, {
    string_flags(value, values, output, list)
});
export!(reovim_did_set_opt_flags, (value:*const u8, values:*const *const u8, output:*mut u32, list:bool) -> *const u8, h, {
    if string_flags(value, values, output, list) == 0 { h.invalid_argument } else { ptr::null() }
});
unsafe fn option_values(h: &OptionHost, index: i32, length: *mut usize) -> *const *const u8 {
    unsafe {
        let index = if index == h.view_index {
            h.session_index
        } else if index == h.fileformats_index {
            h.fileformat_index
        } else {
            index
        };
        let option = option_ptr(h, index);
        if !length.is_null() {
            *length = load(option, h.option_values_len);
        }
        load(option, h.option_values)
    }
}
export!(reovim_opt_values, (index:i32, length:*mut usize) -> *const *const u8, h, {
    option_values(h, index, length)
});
export!(reovim_check_str_opt, (index:i32, value:*mut *mut u8) -> i32, h, {
    let mut value = value;
    let option = option_ptr(h,index);
    if value.is_null() { value = load(option, h.option_var); }
    let list = load::<u32>(option, h.option_flags) & ((1 << 10) | (1 << 11)) != 0;
    string_flags(*value, option_values(h, index, ptr::null_mut()), load(option, h.option_flags_var), list)
});
export!(reovim_did_set_option_listflag, (value:*const u8, allowed:*const u8, buffer:*mut u8, capacity:usize) -> *const u8, h, {
    let allowed = bytes(allowed);
    for &character in bytes(value) {
        if !allowed.contains(&character) {
            return reovim_illegal_char(buffer, capacity, character as i32, h);
        }
    }
    ptr::null()
});
export!(reovim_check_illegal_path_names, (value:*const u8, flags:u32) -> bool, h, {
    if flags & ((1 << 17) | (1 << 21)) == 0 { return false; }
    let filename = if *h.secure != 0 { b"/\\*?[|;&<>\r\n".as_slice() } else { b"/\\*?[<>\r\n".as_slice() };
    bytes(value).iter().any(|character|
        (flags & (1 << 17) != 0 && filename.contains(character))
        || (flags & (1 << 21) != 0 && b"*?[|;&<>\r\n".contains(character)))
});
export!(reovim_check_signcolumn, (value:*mut u8, window:*mut c_void) -> i32, h, {
    let value = if !value.is_null() { value }
        else if !window.is_null() { load(window, h.window_sign_option) } else { h.empty };
    let text = bytes(value);
    if text.is_empty() { return 0; }
    let (minimum, maximum);
    if string_flags(value, h.sign_values, ptr::null_mut(), false) != 0 {
        if window.is_null() { return 1; }
        let w = &*h.windows;
        if text.starts_with(b"no") { minimum = -1; maximum = -1; }
        else if text.starts_with(b"nu") && (load::<i32>(window, w.win_number) != 0 || load::<i32>(window, w.win_relativenumber) != 0) { minimum = -2; maximum = -2; }
        else if text.starts_with(b"yes:") { minimum = (text[4] - b'0') as i32; maximum = minimum; }
        else if text[0] == b'y' { minimum = 1; maximum = 1; }
        else if text.starts_with(b"auto:") { minimum = 0; maximum = (text[5] - b'0') as i32; }
        else { minimum = 0; maximum = 1; }
    } else {
        if text.len() != 8 || !text.starts_with(b"auto:") || !text[5].is_ascii_digit() || text[6] != b'-' || !text[7].is_ascii_digit() { return 0; }
        minimum = (text[5] - b'0') as i32; maximum = (text[7] - b'0') as i32;
        if minimum < 1 || maximum < 2 || minimum > 8 || minimum >= maximum { return 0; }
        if window.is_null() { return 1; }
    }
    *field::<i32>(window, h.window_min_sign_width) = minimum;
    *field::<i32>(window, h.window_max_sign_width) = maximum;
    let width = if minimum <= 0 { 0 } else { maximum.min(load::<i32>(window, h.window_sign_width)) };
    *field::<i32>(window, h.window_sign_width) = minimum.max(width);
    1
});
export!(reovim_check_stl_option, (value:*const u8) -> *const u8, h, {
    let mut value = value;
    let mut depth = 0;
    let keys = bytes(h.status_keys);
    while *value != 0 {
        if *value != b'%' {
            value = value.add(1);
            if *value != b'%' {
                value = crate::text_unicode::reovim_text_strchr(value, i32::from(b'%'));
                if value.is_null() { break; }
            }
        }
        value = value.add(1);
        if matches!(*value, b'%' | b'<' | b'=') { value = value.add(1); continue; }
        if *value == b')' { value = value.add(1); depth -= 1; if depth < 0 { break; } continue; }
        if *value == b'-' { value = value.add(1); }
        while (*value).is_ascii_digit() { value = value.add(1); }
        if *value == b'*' { continue; }
        if *value == b'.' { value = value.add(1); while (*value).is_ascii_digit() { value = value.add(1); } }
        if *value == b'(' { depth += 1; continue; }
        if *value == 0 || !keys.contains(&*value) {
            return reovim_illegal_char(h.status_error, h.status_error_capacity, *value as i32, h);
        }
        if *value == b'{' {
            value = value.add(1);
            let reevaluate = *value == b'%';
            if reevaluate {
                value = value.add(1);
                if *value == b'}' { return reovim_illegal_char(h.status_error, h.status_error_capacity, b'}' as i32, h); }
            }
            if reevaluate {
                while *value != 0 && (*value != b'}' || *value.sub(1) != b'%') { value = value.add(1); }
                if *value == 0 { return h.unclosed_expression; }
            } else if *value != b'}' {
                value = crate::text_unicode::reovim_text_strchr(value, i32::from(b'}'));
                if value.is_null() { return h.unclosed_expression; }
            }
        }
    }
    if depth != 0 { h.unbalanced_groups } else { ptr::null() }
});

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OptionString {
    pub data: *mut u8,
    pub size: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union OptionData {
    pub boolean: i32,
    pub number: i64,
    pub string: OptionString,
}
#[repr(C)]
pub struct OptionSet {
    pub variable: *mut c_void,
    pub index: i32,
    pub flags: i32,
    pub old: OptionData,
    pub new: OptionData,
    pub value_checked: bool,
    pub value_changed: bool,
    pub restore_chartab: bool,
    pub error: *mut u8,
    pub error_capacity: usize,
    pub window: *mut c_void,
    pub buffer: *mut c_void,
}
unsafe fn option_text(args: *mut OptionSet) -> *mut u8 {
    unsafe { *(*args).variable.cast::<*mut u8>() }
}
pub(crate) unsafe fn free_option(h: &OptionHost, value: *mut u8) {
    unsafe {
        if value != h.empty {
            ((*(*h.windows).values).free)(value.cast());
        }
    }
}
export!(reovim_did_set_str_generic, (args:*mut OptionSet) -> *const u8, h, {
    if reovim_check_str_opt((*args).index, (*args).variable.cast(), h) == 0 {
        h.invalid_argument
    } else { ptr::null() }
});
export!(reovim_clear_string_option, (value:*mut *mut u8) -> (), h, {
    free_option(h, *value);
    *value = h.empty;
});
export!(reovim_didset_string_options, () -> (), h, {
    for index in 0..h.string_option_count {
        reovim_check_str_opt(*h.string_option_indices.add(index), ptr::null_mut(), h);
    }
});
export!(reovim_did_set_backspace, (args:*mut OptionSet) -> *const u8, h, {
    if (**h.backspace).is_ascii_digit() {
        return if **h.backspace != b'2' { h.invalid_argument } else { ptr::null() };
    }
    reovim_did_set_str_generic(args, h)
});
export!(reovim_did_set_backupext_or_patchmode, (_args:*mut OptionSet) -> *const u8, h, {
    let backup = *h.backup_extension;
    let patch = *h.patch_extension;
    let backup = if *backup == b'.' { backup.add(1) } else { backup };
    let patch = if *patch == b'.' { patch.add(1) } else { patch };
    if *backup == *patch && bytes(backup) == bytes(patch) { h.backup_equal_error } else { ptr::null() }
});
export!(reovim_did_set_breakat, (_args:*mut OptionSet) -> *const u8, h, {
    ptr::write_bytes(h.breakat_flags, 0, 256);
    if !(*h.breakat).is_null() {
        for &character in bytes(*h.breakat) { *h.breakat_flags.add(character as usize) = 1; }
    }
    ptr::null()
});
export!(reovim_did_set_breakindentopt, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    let local = variable == field(window, h.window_briopt);
    if !(h.briopt)(*variable, if local { window } else { ptr::null_mut() }) {
        return h.invalid_argument;
    }
    if local && load::<i32>(window, h.window_briopt_list) != 0 { (h.all_redraw)(40); }
    ptr::null()
});
export!(reovim_did_set_comments, (args:*mut OptionSet) -> *const u8, h, {
    let mut text = option_text(args);
    while *text != 0 {
        let mut error = ptr::null();
        while *text != 0 && *text != b':' {
            if !b"nbsmexflrO".contains(&*text) && !(*text).is_ascii_digit() && *text != b'-' {
                error = reovim_illegal_char((*args).error, (*args).error_capacity, *text as i32, h);
                break;
            }
            text = text.add(1);
        }
        let previous = *text;
        text = text.add(1);
        if previous == 0 { error = c"E524: Missing colon".as_ptr().cast(); }
        else if matches!(*text, b',' | 0) { error = c"E525: Zero length string".as_ptr().cast(); }
        if !error.is_null() { return error; }
        for _ in 0..12 {
            if matches!(*text, 0 | b',') { break; }
            if *text == b'\\' && *text.add(1) != 0 { text = text.add(1); }
            text = text.add(1);
        }
        if !matches!(*text, 0 | b',') {
            let comma = crate::text_unicode::reovim_text_strchr(text, i32::from(b','));
            if comma.is_null() { return ptr::null(); }
            let mut escaped = comma;
            while escaped > text && *escaped.sub(1) == b'\\' { escaped = escaped.sub(1); }
            text = comma;
            if comma.offset_from(escaped) % 2 != 0 {
                text = comma.add(1);
                while *text != 0 && *text != b',' {
                    if *text == b'\\' && *text.add(1) != 0 { text = text.add(1); }
                    text = text.add(1);
                }
            }
        }
        if *text == b',' { text = text.add(1); }
        while *text == b' ' { text = text.add(1); }
    }
    ptr::null()
});
export!(reovim_did_set_commentstring, (args:*mut OptionSet) -> *const u8, _h, {
    let value = option_text(args);
    if *value == 0 { return ptr::null(); }
    let percent = crate::text_unicode::reovim_text_strchr(value, i32::from(b'%'));
    if percent.is_null() || (*percent.add(1) != b's' && !bytes(percent.add(1)).windows(2).any(|part| part == b"%s")) {
        c"E537: 'commentstring' must be empty or contain %s".as_ptr().cast()
    } else { ptr::null() }
});
export!(reovim_did_set_completeopt, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    let mut value = *h.complete_options;
    let mut flags = h.complete_flags;
    if (*args).flags & 2 != 0 {
        value = load(buffer, h.buffer_complete);
        flags = field(buffer, h.buffer_complete_flags);
    } else if (*args).flags & 1 == 0 { *field::<u32>(buffer, h.buffer_complete_flags) = 0; }
    if string_flags(value, h.complete_values, flags, true) == 0 { h.invalid_argument } else { ptr::null() }
});
export!(reovim_did_set_cursorlineopt, (args:*mut OptionSet) -> *const u8, h, {
    let value = option_text(args);
    if *value == 0 || (h.fill_cursorline_flags)(value, (*args).window) == 0 {
        h.invalid_argument
    } else { ptr::null() }
});
export!(reovim_did_set_diffanchors, (args:*mut OptionSet) -> *const u8, h, {
    if (h.diffanchors)((*args).flags & 2 != 0) == 0 { h.invalid_argument } else { ptr::null() }
});
export!(reovim_did_set_display, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args, h);
    if !error.is_null() { return error; }
    (h.init_chartab)();
    (h.validate_message_grid)();
    ptr::null()
});
export!(reovim_did_set_eventignore, (args:*mut OptionSet) -> *const u8, h, {
    if (h.check_events)(option_text(args)) == 0 { h.invalid_argument } else { ptr::null() }
});
export!(reovim_did_set_filetype_or_syntax, (args:*mut OptionSet) -> *const u8, h, {
    let value = option_text(args);
    if !valid_option_name(value,c".-_".as_ptr().cast()) { return h.invalid_argument; }
    (*args).value_changed = bytes((*args).old.string.data) != bytes(value);
    (*args).value_checked = true;
    ptr::null()
});
export!(reovim_did_set_optexpr, (args:*mut OptionSet) -> *const u8, h, {
    let variable = (*args).variable.cast::<*mut u8>();
    let name = (h.scriptlocal_name)(*variable);
    if !name.is_null() {
        free_option(h, *variable);
        *variable = name;
    }
    ptr::null()
});
export!(reovim_did_set_foldexpr, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    reovim_did_set_optexpr(args, h);
    if (h.fold_expression)(window) { (h.fold_update)(window); }
    ptr::null()
});
export!(reovim_did_set_foldignore, (args:*mut OptionSet) -> *const u8, h, {
    if (h.fold_indent)((*args).window) { (h.fold_update)((*args).window); }
    ptr::null()
});
export!(reovim_did_set_foldmarker, (args:*mut OptionSet) -> *const u8, h, {
    let text = option_text(args);
    let comma = crate::text_unicode::reovim_text_strchr(text, i32::from(b','));
    if comma.is_null() { return h.comma_error; }
    if comma == text || *comma.add(1) == 0 { return h.invalid_argument; }
    if (h.fold_marker)((*args).window) { (h.fold_update)((*args).window); }
    ptr::null()
});
export!(reovim_did_set_foldmethod, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args, h);
    if !error.is_null() { return error; }
    let window = (*args).window;
    (h.fold_update)(window);
    if (h.fold_diff)(window) { (h.new_fold_level)(); }
    ptr::null()
});
export!(reovim_did_set_helplang, (_args:*mut OptionSet) -> *const u8, h, {
    let value = bytes(*h.help_language);
    for (index, item) in value.chunks(3).enumerate() {
        let last = index * 3 + 3 >= value.len();
        if item.len() == 1 || (item.len() == 3 && (item[2] != b',' || last)) { return h.invalid_argument; }
    }
    ptr::null()
});
export!(reovim_did_set_highlight, (args:*mut OptionSet) -> *const u8, h, {
    if bytes(option_text(args)) != bytes(h.highlight_initial) { h.unsupported_option } else { ptr::null() }
});
export!(reovim_did_set_inccommand, (args:*mut OptionSet) -> *const u8, h, {
    if *h.preview_active { h.invalid_argument } else { reovim_did_set_str_generic(args, h) }
});
export!(reovim_did_set_isopt, (args:*mut OptionSet) -> *const u8, h, {
    if (h.buffer_chartab)((*args).buffer, true) == 0 {
        (*args).restore_chartab = true;
        h.invalid_argument
    } else { ptr::null() }
});
export!(reovim_did_set_iskeyword, (args:*mut OptionSet) -> *const u8, h, {
    if (*args).variable == h.keyword_global.cast() {
        if (h.check_keyword)(option_text(args)) == 0 { return h.invalid_argument; }
        ptr::null()
    } else { reovim_did_set_isopt(args, h) }
});
export!(reovim_did_set_keymodel, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args, h);
    if !error.is_null() { return error; }
    let value = bytes(*h.keymodel);
    *h.keymodel_stop = value.contains(&b'o');
    *h.keymodel_start = value.contains(&b'a');
    ptr::null()
});
export!(reovim_did_set_lispoptions, (args:*mut OptionSet) -> *const u8, h, {
    let value = bytes(option_text(args));
    if !value.is_empty() && value != b"expr:0" && value != b"expr:1" { h.invalid_argument } else { ptr::null() }
});
export!(reovim_did_set_matchpairs, (args:*mut OptionSet) -> *const u8, h, {
    let mut value = option_text(args);
    while *value != 0 {
        if (*value).is_ascii() && *value.add(1) == b':' && *value.add(2) != 0
            && (*value.add(2)).is_ascii() && matches!(*value.add(3), 0 | b',') {
            if *value.add(3) == 0 { break; }
            value = value.add(4);
            continue;
        }
        let mut separator = -1;
        let mut following = -1;
        value = value.add((h.cluster_length)(value) as usize);
        if *value != 0 { separator = *value as i32; value = value.add(1); }
        if *value != 0 {
            following = (h.character)(value);
            value = value.add((h.cluster_length)(value) as usize);
        }
        if separator != b':' as i32 || following == -1 || (*value != 0 && *value != b',') { return h.invalid_argument; }
        if *value == 0 { break; }
        value = value.add(1);
    }
    ptr::null()
});
export!(reovim_did_set_messagesopt, (_args:*mut OptionSet) -> *const u8, h, {
    if (h.messages_changed)() == 0 { h.invalid_argument } else { ptr::null() }
});
export!(reovim_did_set_mkspellmem, (_args:*mut OptionSet) -> *const u8, h, {
    if (h.check_spell_memory)() == 0 { h.invalid_argument } else { ptr::null() }
});
export!(reovim_did_set_selection, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args, h);
    if !error.is_null() { return error; }
    if *h.visual_active { (h.buffer_redraw)(20); }
    ptr::null()
});
export!(reovim_did_set_shellpipe_redir, (args:*mut OptionSet) -> *const u8, h, {
    let mut seen = false;
    let mut text = (*args).new.string.data;
    if *text != 0 && *text != b'%' {
        text = crate::text_unicode::reovim_text_strchr(text, i32::from(b'%'));
        if text.is_null() { return ptr::null(); }
    }
    while *text != 0 {
        if *text != b'%' { text = text.add(1); continue; }
        match *text.add(1) {
            b'%' => { text = text.add(2); }
            b's' if !seen => { seen = true; text = text.add(2); }
            _ => return h.percent_error,
        }
    }
    ptr::null()
});
export!(reovim_did_set_showbreak, (args:*mut OptionSet) -> *const u8, h, {
    let mut text = option_text(args);
    while *text != 0 {
        if (h.pointer_cells)(text) != 1 { return h.showbreak_error; }
        text = text.add((h.cluster_length)(text) as usize);
    }
    ptr::null()
});
export!(reovim_did_set_showcmdloc, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args, h);
    if error.is_null() { (h.compute_columns)(); }
    error
});
export!(reovim_did_set_signcolumn, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    let old = (*args).old.string.data;
    if reovim_check_signcolumn(*variable, if variable == field(window, h.window_sign_option) { window } else { ptr::null_mut() }, h) == 0 { return h.invalid_argument; }
    if (*old == b'n' && *old.add(1) == b'u') || load::<i32>(window, h.window_min_sign_width) == -2 {
        *field::<i32>(window, h.window_nrwidth_lines) = 0;
    }
    ptr::null()
});
export!(reovim_did_set_spellsuggest, (_args:*mut OptionSet) -> *const u8, h, {
    if (h.check_spell_suggestion)() == 0 { h.invalid_argument } else { ptr::null() }
});
export!(reovim_did_set_verbosefile, (_args:*mut OptionSet) -> *const u8, h, {
    (h.verbose_stop)();
    if **h.verbose_file != 0 && (h.verbose_open)() == 0 { h.invalid_argument } else { ptr::null() }
});
export!(reovim_did_set_wildmode, (_args:*mut OptionSet) -> *const u8, h, {
    if (h.check_wildmode)() == 0 { h.invalid_argument } else { ptr::null() }
});

export!(reovim_skip_to_option_part, (value:*const u8) -> *mut u8, _h, {
    let mut value = value;
    if *value == b',' { value = value.add(1); }
    while *value == b' ' { value = value.add(1); }
    value.cast_mut()
});
export!(reovim_copy_option_part, (option:*mut *mut u8, buffer:*mut u8, capacity:usize, separators:*mut u8) -> usize, h, {
    let mut length = 0;
    let mut value = *option;
    let separators = bytes(separators);
    if *value == b'.' { *buffer = *value; length += 1; value = value.add(1); }
    while *value != 0 && !separators.contains(&*value) {
        if *value == b'\\' && *value.add(1) != 0 && separators.contains(&*value.add(1)) { value = value.add(1); }
        if length < capacity - 1 { *buffer.add(length) = *value; length += 1; }
        value = value.add(1);
    }
    *buffer.add(length) = 0;
    if *value != 0 && *value != b',' { value = value.add(1); }
    *option = reovim_skip_to_option_part(value, h);
    length
});
// Validate in one pass, preserving early rejection without a preliminary strlen.
#[inline]
unsafe fn valid_option_name(mut value: *const u8, allowed: *const u8) -> bool {
    unsafe {
        let allowed = bytes(allowed);
        loop {
            let character = *value;
            if character == 0 {
                return true;
            }
            if !character.is_ascii_alphanumeric() && !allowed.contains(&character) {
                return false;
            }
            value = value.add(1);
        }
    }
}
export!(reovim_valid_name, (value:*const u8, allowed:*const u8) -> bool, _h, {
    valid_option_name(value, allowed)
});
export!(reovim_fill_culopt_flags, (value:*mut u8, window:*mut c_void) -> i32, h, {
    let value = if value.is_null() { load(window, h.window_cursorline_option) } else { value };
    let mut remaining = bytes(value);
    let mut flags = 0u8;
    while !remaining.is_empty() {
        for (word, bits) in [(b"line".as_slice(),1), (b"both".as_slice(),5), (b"number".as_slice(),4), (b"screenline".as_slice(),2)] {
            if remaining.starts_with(word) { remaining = &remaining[word.len()..]; flags |= bits; break; }
        }
        if !remaining.is_empty() {
            if remaining[0] != b',' { return 0; }
            remaining = &remaining[1..];
        }
    }
    if flags & 3 == 3 { return 0; }
    *field::<u8>(window, h.window_cursorline_flags) = flags;
    1
});
export!(reovim_magic_isset, () -> bool, h, {
    match *h.magic_override { 1 => true, 2 => false, _ => *h.magic != 0 }
});
export!(reovim_can_bs, (kind:i32) -> bool, h, {
    if kind == b's' as i32 && (h.prompt_buffer)(*(*h.windows).current_buf) { return false; }
    if **h.backspace == b'2' { return kind != b'p' as i32; }
    kind != 0 && (0..=255).contains(&kind) && bytes(*h.backspace).contains(&(kind as u8))
});
export!(reovim_get_fileformat, (buffer:*const c_void) -> i32, h, {
    let buffer = buffer.cast_mut();
    let value = *load::<*mut u8>(buffer, h.buffer_format);
    if load::<i32>(buffer, h.buffer_binary) != 0 || value == b'u' { 0 }
    else if value == b'm' { 2 } else { 1 }
});
export!(reovim_get_fileformat_force, (buffer:*const c_void, command:*const c_void) -> i32, h, {
    let buffer = buffer.cast_mut();
    let command = command.cast_mut();
    let character = if !command.is_null() && load::<i32>(command, h.command_force_format) != 0 {
        load::<i32>(command, h.command_force_format)
    } else {
        let binary = if !command.is_null() && load::<i32>(command, h.command_force_binary) != 0 {
            load::<i32>(command, h.command_force_binary) == 1
        } else { load::<i32>(buffer, h.buffer_binary) != 0 };
        if binary { return 0; }
        *load::<*mut u8>(buffer, h.buffer_format) as i32
    };
    if character == b'u' as i32 { 0 } else if character == b'm' as i32 { 2 } else { 1 }
});
export!(reovim_default_fileformat, () -> i32, h, {
    match **h.fileformats { b'm' => 2, b'd' => 1, _ => 0 }
});
export!(reovim_set_fileformat, (style:i32, flags:i32) -> (), h, {
    let name = match style { 0 => c"unix".as_ptr(), 1 => c"dos".as_ptr(), 2 => c"mac".as_ptr(), _ => ptr::null() };
    if !name.is_null() { (h.set_fileformat_string)(name.cast(), flags); }
    (h.redraw_buffer_status)(*(*h.windows).current_buf);
    *h.tabline_redraw = true;
    *h.need_title = true;
});
export!(reovim_get_scrolloff_value, (window:*mut c_void) -> i64, h, {
    let buffer = load::<*mut c_void>(window, (*h.windows).win_buffer);
    if *h.state & 0x80 != 0 && !load::<*mut c_void>(buffer, h.buffer_terminal).is_null() { return 0; }
    let local = load::<i64>(window, h.window_scrolloff);
    if local < 0 { *h.global_scrolloff } else { local }
});
export!(reovim_get_showbreak_value, (window:*mut c_void) -> *mut u8, h, {
    let value = load::<*mut u8>(window, h.window_showbreak);
    if value.is_null() || *value == 0 { return *h.showbreak; }
    // Short-circuit at the first mismatch or NUL; never scan a long prefix.
    if *value == b'N' && *value.add(1) == b'O' && *value.add(2) == b'N'
        && *value.add(3) == b'E' && *value.add(4) == 0 { h.empty } else { value }
});
export!(reovim_did_set_completeitemalign, (_args:*mut OptionSet) -> *const u8, h, {
    let mut value = *h.itemalign;
    let mut flags = 0;
    let mut seen = [false; 3];
    let mut count = 0;
    while *value != 0 {
        let mut part = [0u8;10];
        reovim_copy_option_part(&mut value, part.as_mut_ptr(), part.len(), c",".as_ptr().cast_mut().cast(), h);
        if count >= 3 { return h.invalid_argument; }
        let kind = match bytes(part.as_ptr()) { b"abbr" => 0, b"kind" => 1, b"menu" => 2, _ => return h.invalid_argument };
        if seen[kind] { return h.invalid_argument; }
        flags = flags * 10 + kind as u32;
        seen[kind] = true;
        count += 1;
    }
    if flags == 0 || count != 3 { return h.invalid_argument; }
    *h.itemalign_flags = flags;
    ptr::null()
});
export!(reovim_did_set_backupcopy, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    let local = (*args).flags & 2 != 0;
    let (value, output) = if local { (load::<*mut u8>(buffer,h.buffer_backupcopy),field::<u32>(buffer,h.buffer_backup_flags)) }
        else { (*h.backupcopy,h.backup_flags) };
    if !local && (*args).flags & 1 == 0 { *field::<u32>(buffer,h.buffer_backup_flags) = 0; }
    if local && *value == 0 { *output = 0; }
    else {
        if string_flags(value,h.backup_values,output,true) == 0 { return h.invalid_argument; }
        if (*output & 7).count_ones() != 1 {
            string_flags((*args).old.string.data,h.backup_values,output,true);
            return h.invalid_argument;
        }
    }
    ptr::null()
});
export!(reovim_did_set_tagcase, (args:*mut OptionSet) -> *const u8, h, {
    let local = (*args).flags & 2 != 0;
    let (value,output) = if local { (load::<*mut u8>((*args).buffer,h.buffer_tagcase),field::<u32>((*args).buffer,h.buffer_tag_flags)) }
        else { (*h.tagcase,h.tag_flags) };
    if local && *value == 0 { *output = 0; }
    else if string_flags(value,h.tag_values,output,false) == 0 { return h.invalid_argument; }
    ptr::null()
});
export!(reovim_did_set_sessionoptions, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args,h);
    if !error.is_null() { return error; }
    if *h.session_flags & 0x1800 == 0x1800 {
        string_flags((*args).old.string.data,h.session_values,h.session_flags,true);
        return h.invalid_argument;
    }
    ptr::null()
});
export!(reovim_did_set_spelloptions, (args:*mut OptionSet) -> *const u8, h, {
    let value = (*args).new.string.data;
    let flags = (*args).flags;
    if flags & 2 == 0 && string_flags(value,h.spell_values,h.spell_flags,true) == 0 { return h.invalid_argument; }
    if flags & 1 == 0 {
        let block = load::<*mut c_void>((*args).window,(*h.windows).win_syntax);
        if string_flags(value,h.spell_values,field(block,h.syntax_spell_flags),true) == 0 { return h.invalid_argument; }
    }
    ptr::null()
});
unsafe fn set_variable_tabstops(
    args: *mut OptionSet,
    h: &OptionHost,
    offset: usize,
    fold: bool,
) -> *const u8 {
    unsafe {
        let value = option_text(args);
        let slot = field::<*mut i32>((*args).buffer, offset);
        if *value == 0 || (*value == b'0' && *value.add(1) == 0) {
            ((*(*h.windows).values).free)((*slot).cast());
            *slot = ptr::null_mut();
            return ptr::null();
        }
        let text = bytes(value);
        for (index, &character) in text.iter().enumerate() {
            if character.is_ascii_digit()
                || (character == b',' && index > 0 && text[index - 1] != b',')
            {
                continue;
            }
            return h.invalid_argument;
        }
        let old = *slot;
        if !crate::regex::reovim_tabstop_set(value, slot, h.indent) {
            return h.invalid_argument;
        }
        ((*(*h.windows).values).free)(old.cast());
        if fold && (h.fold_indent)((*args).window) {
            (h.fold_update)((*args).window);
        }
        ptr::null()
    }
}
export!(reovim_did_set_varsofttabstop, (args:*mut OptionSet) -> *const u8, h, {
    set_variable_tabstops(args,h,h.buffer_soft_tabstops,false)
});
export!(reovim_did_set_vartabstop, (args:*mut OptionSet) -> *const u8, h, {
    set_variable_tabstops(args,h,h.buffer_tabstops,true)
});
export!(reovim_did_set_titleiconstring, (args:*mut OptionSet, flag:i32) -> *const u8, h, {
    let value = option_text(args);
    if bytes(value).contains(&b'%') && reovim_check_stl_option(value,h).is_null() { *h.title_syntax |= flag; }
    else { *h.title_syntax &= !flag; }
    (h.title_changed)();
    ptr::null()
});
export!(reovim_get_encoded_char_adv, (pointer:*mut *const u8) -> u32, h, {
    let text = *pointer;
    if *text == b'\\' && matches!(*text.add(1),b'x'|b'u'|b'U') {
        let count = match *text.add(1) { b'x'=>1,b'u'=>2,_=>4 };
        let mut number = 0i64;
        for _ in 0..count {
            *pointer = (*pointer).add(2);
            let value = (h.hex_pair)(*pointer);
            if value < 0 { return 0; }
            number = number * 256 + value as i64;
        }
        *pointer = (*pointer).add(2);
        if (h.char_cells)(number as i32)>1 { 0 } else { (h.glyph_from_char)(number as i32) }
    } else {
        let length = (h.cluster_length)(text);
        let mut first = 0;
        let glyph = (h.glyph_from_text)(text,&mut first);
        *pointer = (*pointer).add(length as usize);
        if (length==1 && first>127) || (h.char_cells)(first)>1 { 0 } else { glyph }
    }
});

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OptionValue {
    pub kind: i32,
    pub data: OptionData,
}
unsafe fn duplicate_option_text(h: &OptionHost, text: &[u8]) -> *mut u8 {
    unsafe {
        let value = ((*(*h.windows).values).malloc)(text.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text.as_ptr(), value, text.len());
        *value.add(text.len()) = 0;
        value
    }
}
export!(reovim_optval_free, (value:OptionValue) -> (), h, {
    if value.kind==2 && value.data.string.data!=h.empty {
        ((*(*h.windows).values).free)(value.data.string.data.cast());
    }
});
export!(reovim_optval_copy, (value:OptionValue) -> OptionValue, h, {
    if value.kind!=2 { return value; }
    let text=value.data.string;
    if text.data.is_null() {
        OptionValue{kind:2,data:OptionData{string:OptionString{data:ptr::null_mut(),size:0}}}
    } else {
        let source=core::slice::from_raw_parts(text.data,text.size);
        OptionValue{kind:2,data:OptionData{string:OptionString{data:duplicate_option_text(h,source),size:text.size}}}
    }
});
export!(reovim_optval_equal, (left:OptionValue,right:OptionValue) -> bool, _h, {
    if left.kind!=right.kind { return false; }
    match left.kind {
        -1=>true,
        0=>left.data.boolean==right.data.boolean,
        1=>left.data.number==right.data.number,
        2=>{
            let a=left.data.string;let b=right.data.string;
            if a.size!=b.size { return false; }
            if a.data==b.data { return true; }
            if a.size >= 256 {
                // Avoid native dispatch for a mismatch or NUL at the first byte.
                let first = *a.data;
                if first != *b.data { return false; }
                if first == 0 { return true; }
                // Preserve first-NUL equality within the declared storage bound.
                return strncmp(a.data.cast(), b.data.cast(), a.size) == 0;
            }
            let mut index = 0;
            if a.size >= 32 {
                // String storage covers the declared size. Compare bounded words, but
                // retain strncmp's first-NUL termination even if the suffix differs.
                while a.size - index >= 8 {
                    let x = a.data.add(index).cast::<u64>().read_unaligned();
                    let y = b.data.add(index).cast::<u64>().read_unaligned();
                    if x != y { break; }
                    if x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080 != 0 {
                        return true;
                    }
                    index += 8;
                }
            }
            while index < a.size {
                let x = *a.data.add(index);let y = *b.data.add(index);
                if x!=y { return false; }
                if x==0 { return true; }
                index += 1;
            }
            true
        }
        _=>core::hint::unreachable_unchecked(),
    }
});
export!(reovim_optval_from_varp, (index:i32,variable:*mut c_void) -> OptionValue, h, {
    if variable==field(*(*h.windows).current_buf,h.buffer_changed) {
        return OptionValue{kind:0,data:OptionData{boolean:i32::from((h.buffer_is_changed)())}};
    }
    let kind=load::<i32>(option_ptr(h,index),h.option_type);
    let data=match kind {
        -1=>OptionData{number:0},
        0=>{let value = *variable.cast::<i32>();OptionData{boolean:if value==0 {0}else if value>=1 {1}else{-1}}},
        1=>OptionData{number:*variable.cast::<i64>()},
        2=>{let value = *variable.cast::<*mut u8>();OptionData{string:OptionString{data:value,size:if value.is_null(){0}else{bytes(value).len()}}}},
        _=>core::hint::unreachable_unchecked(),
    };
    OptionValue{kind,data}
});
export!(reovim_set_option_varp, (index:i32,variable:*mut c_void,value:OptionValue,free_old:bool) -> (), h, {
    debug_assert_eq!(load::<i32>(option_ptr(h,index),h.option_type),value.kind);
    if free_old { reovim_optval_free(reovim_optval_from_varp(index,variable,h),h); }
    match value.kind {
        0=>*variable.cast::<i32>()=value.data.boolean,
        1=>*variable.cast::<i64>()=value.data.number,
        2=>*variable.cast::<*mut u8>()=value.data.string.data,
        _=>std::process::abort(),
    }
});
export!(reovim_optval_to_cstr, (value:OptionValue) -> *mut u8, h, {
    match value.kind {
        -1=>duplicate_option_text(h,b""),
        0=>duplicate_option_text(h,if value.data.boolean!=0 {b"true"}else{b"false"}),
        1=>{
            let buffer=((*(*h.windows).values).malloc)(65).cast::<u8>();
            (h.format_number)(buffer,65,value.data.number);
            buffer
        }
        2=>{
            let capacity=value.data.string.size+3;
            let buffer=((*(*h.windows).values).malloc)(capacity).cast::<u8>();
            (h.format_quoted)(buffer,capacity,value.data.string.data);
            buffer
        }
        _=>core::hint::unreachable_unchecked(),
    }
});
export!(reovim_optval_as_object, (value:OptionValue) -> crate::decoration::ApiObject, _h, {
    use crate::decoration::{ApiObject,ApiData,ApiString};
    match value.kind {
        -1=>ApiObject{kind:0,data:ApiData{integer:0}},
        0=>if value.data.boolean== -1 { ApiObject{kind:0,data:ApiData{integer:0}} }
            else { ApiObject{kind:1,data:ApiData{boolean:value.data.boolean!=0}} },
        1=>ApiObject{kind:2,data:ApiData{integer:value.data.number}},
        2=>ApiObject{kind:4,data:ApiData{string:ApiString{data:value.data.string.data,size:value.data.string.size}}},
        _=>core::hint::unreachable_unchecked(),
    }
});
export!(reovim_object_as_optval, (value:crate::decoration::ApiObject,error:*mut bool) -> OptionValue, _h, {
    match value.kind {
        0=>OptionValue{kind:-1,data:OptionData{number:0}},
        1=>OptionValue{kind:0,data:OptionData{boolean:i32::from(value.data.boolean)}},
        2=>OptionValue{kind:1,data:OptionData{number:value.data.integer}},
        4=>OptionValue{kind:2,data:OptionData{string:OptionString{data:value.data.string.data,size:value.data.string.size}}},
        _=>{*error=true;OptionValue{kind:-1,data:OptionData{number:0}}},
    }
});
export!(reovim_option_has_scope, (index:i32,scope:i32) -> bool, h, {
    debug_assert!((0..3).contains(&scope));
    load::<u8>(option_ptr(h,index),h.option_scopes)&(1u8<<scope)!=0
});

unsafe fn redraw_option_titles(h: &OptionHost) {
    unsafe {
        *h.need_title = true;
        *h.tabline_redraw = true;
    }
}
export!(reovim_did_set_binary, (args:*mut OptionSet) -> *const u8, h, {
    reovim_set_options_bin((*args).old.boolean,load((*args).buffer,h.buffer_binary),(*args).flags,h);
    redraw_option_titles(h);
    ptr::null()
});
export!(reovim_did_set_buflisted, (args:*mut OptionSet) -> *const u8, h, {
    let listed=load::<i32>((*args).buffer,h.buffer_listed);
    if (*args).old.boolean!=listed { (h.buflisted_event)((*args).buffer,listed!=0); }
    ptr::null()
});
export!(reovim_did_set_diff, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    (h.diff_adjust)(window);
    if (h.fold_diff)(window) { (h.fold_update)(window); }
    ptr::null()
});
export!(reovim_did_set_equalalways, (args:*mut OptionSet) -> *const u8, h, {
    if *h.equalalways!=0 && (*args).old.boolean==0 { h.equalize_window((*args).window); }
    ptr::null()
});
export!(reovim_did_set_foldnestmax, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    if (h.fold_syntax)(window) || (h.fold_indent)(window) { (h.fold_update)(window); }
    ptr::null()
});
export!(reovim_did_set_helpheight, (_args:*mut OptionSet) -> *const u8, h, {
    let w=&*h.windows;
    if *w.first_win!= *w.last_win && load::<bool>(*w.current_buf,h.buffer_help)
        && (load::<i32>(*w.current_win,w.win_height) as i64)<*h.help_height { h.height(*h.help_height as i32); }
    ptr::null()
});
export!(reovim_did_set_ignorecase, (_args:*mut OptionSet) -> *const u8, h, {
    if *h.highlight_search!=0 { (h.all_redraw)(35); }
    ptr::null()
});
export!(reovim_did_set_iminsert, (_args:*mut OptionSet) -> *const u8, h, {
    (h.show_mode)();
    (h.status_redraw)();
    ptr::null()
});
export!(reovim_did_set_modified, (args:*mut OptionSet) -> *const u8, h, {
    let buffer=(*args).buffer;
    if (*args).new.boolean==0 { (h.save_file_format)(buffer); }
    redraw_option_titles(h);
    *field::<bool>(buffer,h.buffer_modified_was_set)=(*args).new.boolean!=0;
    ptr::null()
});
export!(reovim_did_set_number_relativenumber, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    if *load::<*mut u8>(window,(*h.windows).win_statuscolumn)!=0 { *field::<i32>(window,h.window_nrwidth_lines)=0; }
    reovim_check_signcolumn(ptr::null_mut(),window,h);
    ptr::null()
});
export!(reovim_did_set_numberwidth, (args:*mut OptionSet) -> *const u8, h, {
    *field::<i32>((*args).window,h.window_nrwidth_lines)=0;
    ptr::null()
});
export!(reovim_did_set_previewwindow, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    if load::<i32>(window,h.window_preview)==0 { return ptr::null(); }
    let w=&*h.windows;
    let mut other = *w.first_win;
    while !other.is_null() {
        if load::<i32>(other,h.window_preview)!=0 && other!=window {
            *field::<i32>(window,h.window_preview)=0;
            return (h.preview_window_error)();
        }
        other=load(other,w.win_next);
    }
    ptr::null()
});
export!(reovim_did_set_pumblend, (_args:*mut OptionSet) -> *const u8, h, {
    (h.invalidate_blends)();
    if (h.popup_drawn)() { (h.popup_redraw)(); }
    ptr::null()
});
export!(reovim_did_set_readonly, (args:*mut OptionSet) -> *const u8, h, {
    let buffer=(*args).buffer;
    let readonly=load::<i32>(buffer,h.buffer_readonly)!=0;
    if !readonly && (*args).flags&2==0 { *h.readonly_mode=false; }
    if readonly { *field::<bool>(buffer,h.buffer_warned)=false; }
    redraw_option_titles(h);
    ptr::null()
});
export!(reovim_did_set_scrollback, (args:*mut OptionSet) -> *const u8, h, {
    let terminal=load::<*mut c_void>((*args).buffer,h.buffer_terminal);
    if !terminal.is_null() && (*args).new.number<(*args).old.number { (h.scrollback_changed)(terminal); }
    ptr::null()
});
export!(reovim_did_set_scrollbind, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    if load::<i32>(window,h.window_scrollbind)==0 { return ptr::null(); }
    (h.check_scrollbind)(false);
    *field::<i32>(window,h.window_scrollbind_pos)=(h.get_topline)(window);
    ptr::null()
});
export!(reovim_did_set_shiftwidth_tabstop, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    let buffer=(*args).buffer;
    if (h.fold_indent)(window) { (h.fold_update)(window); }
    if (*args).variable==field(buffer,h.buffer_shiftwidth) || load::<i64>(buffer,h.buffer_shiftwidth)==0 { (h.parse_cino)(buffer); }
    ptr::null()
});
export!(reovim_did_set_smoothscroll, (args:*mut OptionSet) -> *const u8, h, {
    if load::<i32>((*args).window,h.window_smoothscroll)==0 { *field::<i32>((*args).window,(*h.windows).win_skipcol)=0; }
    ptr::null()
});
export!(reovim_did_set_spell, (args:*mut OptionSet) -> *const u8, h, {
    if load::<i32>((*args).window,(*h.windows).win_spell)!=0 { (h.spell_language)((*args).window) } else { ptr::null() }
});
export!(reovim_did_set_swapfile, (args:*mut OptionSet) -> *const u8, h, {
    if load::<i32>((*args).buffer,h.buffer_swapfile)!=0 && *h.update_count!=0 { (h.open_swap)((*args).buffer); }
    else { (h.close_swap)((*args).buffer,true); }
    ptr::null()
});
export!(reovim_did_set_textwidth, (_args:*mut OptionSet) -> *const u8, h, {
    let w=&*h.windows;
    let mut tab = *w.first_tab;
    while !tab.is_null() {
        let mut window=if tab== *w.current_tab { *w.first_win } else { load(tab,w.tab_first) };
        while !window.is_null() {
            h.check_colorcolumn(window);
            window=load(window,w.win_next);
        }
        tab=load(tab,w.tab_next);
    }
    ptr::null()
});
export!(reovim_did_set_titlelen, (args:*mut OptionSet) -> *const u8, h, {
    if *h.startup!=2 && (*args).old.number!= *h.title_length { *h.need_title=true; }
    ptr::null()
});
export!(reovim_did_set_global_undolevels, (value:i64,old:i64) -> *const u8, h, {
    *h.undo_levels=old;
    (h.undo_sync)(true);
    *h.undo_levels=value;
    ptr::null()
});
export!(reovim_did_set_buflocal_undolevels, (buffer:*mut c_void,value:i64,old:i64) -> *const u8, h, {
    *field::<i64>(buffer,h.buffer_undolevels)=old;
    (h.undo_sync)(true);
    *field::<i64>(buffer,h.buffer_undolevels)=value;
    ptr::null()
});
export!(reovim_did_set_undolevels, (args:*mut OptionSet) -> *const u8, h, {
    let variable=(*args).variable;
    if variable==h.undo_levels.cast() { reovim_did_set_global_undolevels((*args).new.number,(*args).old.number,h); }
    else if variable==field((*args).buffer,h.buffer_undolevels) { reovim_did_set_buflocal_undolevels((*args).buffer,(*args).new.number,(*args).old.number,h); }
    ptr::null()
});
export!(reovim_did_set_updatecount, (args:*mut OptionSet) -> *const u8, h, {
    if *h.update_count!=0 && (*args).old.number==0 { (h.open_swapfiles)(); }
    ptr::null()
});
export!(reovim_did_set_wildchar, (args:*mut OptionSet) -> *const u8, h, {
    let character = *(*args).variable.cast::<i64>();
    if matches!(character,3|10|13) || character==h.key_enter as i64 { h.invalid_argument } else { ptr::null() }
});
export!(reovim_did_set_winblend, (args:*mut OptionSet) -> *const u8, h, {
    if (*args).new.number!=(*args).old.number {
        let window=(*args).window;
        *field::<i64>(window,h.window_blend)=load::<i64>(window,h.window_blend).clamp(0,100);
        *field::<i32>(window,(*h.windows).win_highlight_update)=1;
        (h.check_blending)(window);
    }
    ptr::null()
});
export!(reovim_did_set_window, (_args:*mut OptionSet) -> *const u8, h, {
    if *h.window_lines<1 || *h.window_lines>= *h.screen_rows as i64 { *h.window_lines = *h.screen_rows as i64-1; }
    ptr::null()
});
export!(reovim_did_set_winheight, (_args:*mut OptionSet) -> *const u8, h, {
    let w=&*h.windows;
    if *w.first_win!= *w.last_win && (load::<i32>(*w.current_win,w.win_height) as i64)<*h.desired_height { h.height(*h.desired_height as i32); }
    ptr::null()
});
export!(reovim_did_set_winwidth, (_args:*mut OptionSet) -> *const u8, h, {
    let w=&*h.windows;
    if *w.first_win!= *w.last_win && (load::<i32>(*w.current_win,w.win_width) as i64)<*h.desired_width { h.width(*h.desired_width as i32); }
    ptr::null()
});
export!(reovim_did_set_wrap, (args:*mut OptionSet) -> *const u8, h, {
    let w=&*h.windows;
    let window=(*args).window;
    if load::<i32>(window,w.win_wrap)!=0 { *field::<i32>(window,w.win_leftcol)=0; }
    else { *field::<i32>(window,w.win_skipcol)=0; }
    ptr::null()
});

export!(reovim_did_set_mousescroll, (_args:*mut OptionSet) -> *const u8, h, {
    let mut vertical = -1;
    let mut horizontal = -1;
    for part in bytes(*h.mouse_scroll).split(|&character|character==b',') {
        if part.len()<=4 { return h.invalid_argument; }
        let output=if part.starts_with(b"ver:") { &mut vertical }
            else if part.starts_with(b"hor:") { &mut horizontal } else { return h.invalid_argument; };
        if *output!= -1 { return h.invalid_argument; }
        if part[4..].iter().any(|character|!character.is_ascii_digit()) { return c"E5080: Digit expected".as_ptr().cast(); }
        let mut number=0i32;
        for &character in &part[4..] {
            let Some(next)=number.checked_mul(10).and_then(|value|value.checked_add((character-b'0')as i32)) else { return h.invalid_argument; };
            number=next;
        }
        *output=number as i64;
    }
    *h.mouse_vertical=if vertical== -1 {3}else{vertical};
    *h.mouse_horizontal=if horizontal== -1 {6}else{horizontal};
    ptr::null()
});
export!(reovim_did_set_complete, (args:*mut OptionSet) -> *const u8, h, {
    let mut value=option_text(args);
    let mut before=0;
    while *value!=0 {
        let mut part=[0u8;512];
        let mut length=0;
        let mut escape=false;
        while *value!=0 && (*value!=b',' || escape) && length<part.len()-1 {
            if *value==b'\\' && *value.add(1)==b',' { escape=true;value=value.add(1); }
            else { escape=false;part[length] = *value;length+=1; }
            value=value.add(1);
        }
        if part[0]==0 || !b".wbuksid]tUfFo".contains(&part[0]) {
            return reovim_illegal_char((*args).error,(*args).error_capacity,part[0] as i32,h);
        }
        if !b"ksF".contains(&part[0]) && part[1]!=0 && part[1]!=b'^' { before=part[0]; }
        else if let Some(caret)=part[..length].iter().position(|&character|character==b'^') {
            part[caret]=0;
            if caret+1==length || part[caret+1..length].iter().any(|character|!character.is_ascii_digit()) { before=b'^'; }
        }
        if before!=0 {
            return if (*args).error.is_null() { ptr::null() }
                else { reovim_illegal_char_after_chr((*args).error,(*args).error_capacity,before as i32,h) };
        }
        while matches!(*value,b','|b' ') { value=value.add(1); }
    }
    if (h.completion_callbacks)(args)==0 {
        return reovim_illegal_char_after_chr((*args).error,(*args).error_capacity,b'F' as i32,h);
    }
    ptr::null()
});
export!(reovim_did_set_shada, (args:*mut OptionSet) -> *const u8, h, {
    let mut value = *h.shada;
    while *value!=0 {
        if !b"!\"%'/:<@cfhnrs".contains(&*value) {
            return reovim_illegal_char((*args).error,(*args).error_capacity,*value as i32,h);
        }
        match *value {
            b'n'=>break,
            b'r'=>{value=value.add(1);while *value!=0 && *value!=b',' {value=value.add(1);}},
            b'%'=>{value=value.add(1);while (*value).is_ascii_digit() {value=value.add(1);}},
            b'!'|b'h'|b'c'=>value=value.add(1),
            _=>{
                value=value.add(1);
                while (*value).is_ascii_digit() {value=value.add(1);}
                if !(*value.sub(1)).is_ascii_digit() {
                    if (*args).error.is_null() {return h.empty;}
                    (h.format_missing)((*args).error,(*args).error_capacity,*value.sub(1) as i32);
                    return (*args).error;
                }
            }
        }
        if *value==b',' {value=value.add(1);}
        else if *value!=0 {return if (*args).error.is_null(){h.empty}else{c"E527: Missing comma".as_ptr().cast()};}
    }
    if **h.shada!=0 && (h.shada_parameter)(b'\'' as i32)<0 { return c"E528: Must specify a ' value".as_ptr().cast(); }
    ptr::null()
});
export!(reovim_check_chars_options, () -> *const u8, h, {
    let w=&*h.windows;
    if !reovim_set_chars_option(*w.current_win,*h.listchars,1,false,ptr::null_mut(),0,h).is_null() {return h.listchars_conflict;}
    if !reovim_set_chars_option(*w.current_win,*h.fillchars,0,false,ptr::null_mut(),0,h).is_null() {return h.fillchars_conflict;}
    let mut tab = *w.first_tab;
    while !tab.is_null() {
        let mut window=if tab== *w.current_tab{*w.first_win}else{load(tab,w.tab_first)};
        while !window.is_null() {
            if !reovim_set_chars_option(window,load(window,h.window_listchars),1,true,ptr::null_mut(),0,h).is_null(){return h.listchars_conflict;}
            if !reovim_set_chars_option(window,load(window,h.window_fillchars),0,true,ptr::null_mut(),0,h).is_null(){return h.fillchars_conflict;}
            window=load(window,w.win_next);
        }
        tab=load(tab,w.tab_next);
    }
    ptr::null()
});
export!(reovim_did_set_ambiwidth, (args:*mut OptionSet) -> *const u8, h, {
    let error=reovim_did_set_str_generic(args,h);
    if !error.is_null(){return error;}
    reovim_check_chars_options(h)
});
export!(reovim_did_set_emoji, (_args:*mut OptionSet) -> *const u8, h, {
    if reovim_check_str_opt(h.ambiwidth_index,ptr::null_mut(),h)==0{return h.invalid_argument;}
    reovim_check_chars_options(h)
});
export!(reovim_did_set_helpfile, (_args:*mut OptionSet) -> *const u8, h, {
    if *h.didset_vim { (h.unset_environment)(c"VIM".as_ptr().cast()); }
    if *h.didset_runtime { (h.unset_environment)(c"VIMRUNTIME".as_ptr().cast()); }
    ptr::null()
});
export!(reovim_did_set_fileformat, (args:*mut OptionSet) -> *const u8, h, {
    let buffer=(*args).buffer;
    let old=(*args).old.string.data;
    if load::<i32>(buffer,h.buffer_modifiable)==0 && (*args).flags&1==0 {return h.modifiable_error;}
    let error=reovim_did_set_str_generic(args,h);
    if !error.is_null(){return error;}
    (h.redraw_titles)();
    (h.memline_flags)(buffer);
    if reovim_get_fileformat(buffer,h)==2 || *old==b'm'{(h.redraw_buffer)(buffer,40);}
    ptr::null()
});
export!(reovim_did_set_guicursor, (_args:*mut OptionSet) -> *const u8, h, {
    let error=h.parse_cursor_shape(2);
    if !error.is_null(){return error;}
    if *h.visual_active {
        let window = *(*h.windows).current_win;
        (h.redraw_window_line)(window,load(window,(*h.windows).win_cursor));
    }
    ptr::null()
});
export!(reovim_did_set_spellfile, (args:*mut OptionSet) -> *const u8, h, {
    if !(h.valid_spellfile)(option_text(args)){h.invalid_argument}else{(h.spell_option)()}
});
export!(reovim_did_set_spelllang, (args:*mut OptionSet) -> *const u8, h, {
    if !(h.valid_spelllang)(option_text(args)){h.invalid_argument}else{(h.spell_option)()}
});
export!(reovim_did_set_virtualedit, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    let local=(*args).flags&2!=0;
    let (value,flags)=if local {(load::<*mut u8>(window,h.window_virtualedit),field::<u32>(window,h.window_virtual_flags))}
        else{(*h.virtualedit,h.virtual_flags)};
    if local && *value==0{*flags=0;}
    else {
        if string_flags(value,h.virtual_values,flags,true)==0{return h.invalid_argument;}
        if bytes(value)!=bytes((*args).old.string.data){
            (*h.windows).validate_virtual_column(window);
            h.advance_column(window,load(window,h.window_virtual_column));
        }
    }
    ptr::null()
});

#[repr(C)]
pub struct CharEntry {
    pub character: *mut u32,
    pub name: OptionString,
    pub default: *const u8,
    pub fallback: *const u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ListChars {
    pub eol: u32,
    pub extends: u32,
    pub precedes: u32,
    pub nbsp: u32,
    pub space: u32,
    pub tab1: u32,
    pub tab2: u32,
    pub tab3: u32,
    pub leadtab1: u32,
    pub leadtab2: u32,
    pub leadtab3: u32,
    pub lead: u32,
    pub trail: u32,
    pub multispace: *mut u32,
    pub leadmultispace: *mut u32,
    pub conceal: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FillChars {
    pub characters: [u32; 21],
}

export!(reovim_set_chars_option, (window:*mut c_void, value:*const u8, what:i32, apply:bool, error:*mut u8, capacity:usize) -> *const u8, h, {
    let list = what == 1;
    let (table, count, local_offset, global) = if list {
        (h.list_char_table, h.list_char_table_count, h.window_listchars, h.listchars)
    } else {
        (h.fill_char_table, h.fill_char_table_count, h.window_fillchars, h.fillchars)
    };
    let value = if *load::<*const u8>(window, local_offset) == 0 { *global } else { value };
    let mut last_multi = [ptr::null(); 2];
    let mut lengths = [0usize; 2];
    for round in 0..=usize::from(apply) {
        let mut has_tab = false;
        let mut has_leadtab = false;
        if round != 0 {
            for index in 0..count {
                let entry = &*table.add(index);
                if !entry.character.is_null() {
                    let default = if !entry.default.is_null() && (h.pointer_cells)(entry.default) == 1 { entry.default } else { entry.fallback };
                    *entry.character = (h.glyph_from_string)(default);
                }
            }
            if list {
                // Native storage owns these arrays after the window state is copied below.
                (*h.list_char_state).tab1 = 0;
                (*h.list_char_state).tab3 = 0;
                (*h.list_char_state).leadtab1 = 0;
                (*h.list_char_state).leadtab3 = 0;
                for (index, length) in lengths.iter().copied().enumerate() {
                    let array = if length == 0 { ptr::null_mut() } else {
                        let array = ((*(*h.windows).values).malloc)((length + 1) * size_of::<u32>()).cast::<u32>();
                        *array.add(length) = 0;
                        array
                    };
                    if index == 0 { (*h.list_char_state).multispace = array; }
                    else { (*h.list_char_state).leadmultispace = array; }
                }
            }
        }
        let mut position = value;
        while *position != 0 {
            let mut matched = false;
            for index in 0..count {
                let entry = &*table.add(index);
                let name = core::slice::from_raw_parts(entry.name.data, entry.name.size);
                if !bounded_string_equal(position, name.as_ptr(), name.len()) || *position.add(name.len()) != b':' { continue; }
                let mut next = position.add(name.len() + 1);
                let multi = if list && name == b"multispace" { Some(0) }
                    else if list && name == b"leadmultispace" { Some(1) } else { None };
                if let Some(multi) = multi {
                    let mut length = 0;
                    while !matches!(*next, 0 | b',') {
                        let character = reovim_get_encoded_char_adv(&mut next, h);
                        if round == 0 && character == 0 {
                            return reovim_field_value_err(error, capacity, h.char_width_error, entry.name.data, h);
                        }
                        if round != 0 && position == last_multi[multi] {
                            let output = if multi == 0 { (*h.list_char_state).multispace } else { (*h.list_char_state).leadmultispace };
                            *output.add(length) = character;
                        }
                        length += 1;
                    }
                    if round == 0 {
                        if length == 0 { return reovim_field_value_err(error, capacity, h.char_count_error, entry.name.data, h); }
                        lengths[multi] = length;
                        last_multi[multi] = position;
                    }
                } else {
                    if *next == 0 { return reovim_field_value_err(error, capacity, h.char_count_error, entry.name.data, h); }
                    let first = reovim_get_encoded_char_adv(&mut next, h);
                    if first == 0 { return reovim_field_value_err(error, capacity, h.char_width_error, entry.name.data, h); }
                    let is_tab = entry.character == ptr::addr_of_mut!((*h.list_char_state).tab2);
                    let is_leadtab = entry.character == ptr::addr_of_mut!((*h.list_char_state).leadtab2);
                    let mut second = 0;
                    let mut third = 0;
                    if is_tab || is_leadtab {
                        if *next == 0 { return reovim_field_value_err(error, capacity, h.char_count_error, entry.name.data, h); }
                        second = reovim_get_encoded_char_adv(&mut next, h);
                        if second == 0 { return reovim_field_value_err(error, capacity, h.char_width_error, entry.name.data, h); }
                        if !matches!(*next, 0 | b',') {
                            third = reovim_get_encoded_char_adv(&mut next, h);
                            if third == 0 { return reovim_field_value_err(error, capacity, h.char_width_error, entry.name.data, h); }
                        }
                        has_tab |= is_tab;
                        has_leadtab |= is_leadtab;
                    }
                    if !matches!(*next, 0 | b',') { return reovim_field_value_err(error, capacity, h.char_count_error, entry.name.data, h); }
                    if round != 0 {
                        if is_tab {
                            (*h.list_char_state).tab1 = first;
                            (*h.list_char_state).tab2 = second;
                            (*h.list_char_state).tab3 = third;
                        } else if is_leadtab {
                            (*h.list_char_state).leadtab1 = first;
                            (*h.list_char_state).leadtab2 = second;
                            (*h.list_char_state).leadtab3 = third;
                        } else if !entry.character.is_null() { *entry.character = first; }
                    }
                }
                position = next;
                matched = true;
                break;
            }
            if !matched { return h.invalid_argument; }
            if *position == b',' { position = position.add(1); }
        }
        if list && has_leadtab && !has_tab { return h.leadtab_error; }
    }
    if apply {
        if list {
            let target = field::<ListChars>(window, h.window_list_char_state);
            let free = (*(*h.windows).values).free;
            free((*target).multispace.cast());
            free((*target).leadmultispace.cast());
            target.write(*h.list_char_state);
        } else {
            field::<FillChars>(window, h.window_fill_char_state).write(*h.fill_char_state);
        }
    }
    ptr::null()
});

export!(reovim_did_set_global_chars_option, (window:*mut c_void, value:*mut u8, what:i32, flags:i32, error:*mut u8, capacity:usize) -> *const u8, h, {
    let offset = if what == 1 { h.window_listchars } else { h.window_fillchars };
    let local = field::<*mut u8>(window, offset);
    let result = reovim_set_chars_option(window, value, what, **local == 0 || flags & 1 == 0, error, capacity, h);
    if !result.is_null() { return result; }
    if flags & 1 == 0 { reovim_clear_string_option(local, h); }
    let w = &*h.windows;
    let mut tab = *w.first_tab;
    while !tab.is_null() {
        let mut window = if tab == *w.current_tab { *w.first_win } else { load(tab, w.tab_first) };
        while !window.is_null() {
            let value: *mut u8 = load(window, offset);
            if *value == 0 { reovim_set_chars_option(window, value, what, true, error, capacity, h); }
            window = load(window, w.win_next);
        }
        tab = load(tab, w.tab_next);
    }
    (h.all_redraw)(40);
    ptr::null()
});

export!(reovim_did_set_chars_option, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    if variable == h.listchars || variable == h.fillchars {
        reovim_did_set_global_chars_option(window, *variable, i32::from(variable == h.listchars), (*args).flags, (*args).error, (*args).error_capacity, h)
    } else if variable == field::<*mut u8>(window, h.window_listchars) || variable == field::<*mut u8>(window, h.window_fillchars) {
        reovim_set_chars_option(window, *variable, i32::from(variable == field::<*mut u8>(window, h.window_listchars)), true, (*args).error, (*args).error_capacity, h)
    } else { ptr::null() }
});

export!(reovim_check_buf_options, (buffer:*mut c_void) -> (), h, {
    for index in 0..h.buffer_strings_before_cino_count {
        let value = field::<*mut u8>(buffer, *h.buffer_strings_before_cino.add(index));
        if (*value).is_null() { *value = h.empty; }
    }
    (h.parse_cino)(buffer);
    for index in 0..h.buffer_strings_after_cino_count {
        let value = field::<*mut u8>(buffer, *h.buffer_strings_after_cino.add(index));
        if (*value).is_null() { *value = h.empty; }
    }
});

const OPTION_COMMA: u32 = 1 << 10;
const OPTION_ONE_COMMA: u32 = (1 << 11) | OPTION_COMMA;
const OPTION_NO_DUP: u32 = 1 << 12;
const OPTION_FLAG_LIST: u32 = 1 << 13;
const OPTION_COLON: u32 = 1 << 25;
const OP_ADD: i32 = 1;
const OP_PREPEND: i32 = 2;
const OP_REMOVE: i32 = 3;

export!(reovim_find_dup_item, (original:*const u8, value:*const u8, length:usize, flags:u32) -> *const u8, _h, {
    if original.is_null() { return ptr::null(); }
    let mut position = original;
    let mut backslashes = 0;
    while *position != 0 {
        if (flags & OPTION_COMMA == 0 || position == original || (*position.sub(1) == b',' && backslashes & 1 == 0))
            && bounded_string_equal(position, value, length)
            && (flags & OPTION_COMMA == 0 || matches!(*position.add(length), 0 | b',')) { return position; }
        if (position.offset_from(original) > 1 && *position.sub(1) == b'\\' && *position.sub(2) != b',')
            || (position == original.add(1) && *position.sub(1) == b'\\') { backslashes += 1; }
        else { backslashes = 0; }
        position = position.add(1);
    }
    ptr::null()
});

unsafe fn bounded_string_equal(left: *const u8, right: *const u8, length: usize) -> bool {
    unsafe {
        if length == 0 {
            return true;
        }
        if *left != *right {
            return false;
        }
        if length >= 16 {
            return strncmp(left.cast(), right.cast(), length) == 0;
        }
        for index in 0..length {
            let byte = *left.add(index);
            if byte != *right.add(index) {
                return false;
            }
            if byte == 0 {
                break;
            }
        }
        true
    }
}
unsafe fn move_option_string(destination: *mut u8, source: *const u8) {
    unsafe {
        ptr::copy(source, destination, bytes(source).len() + 1);
    }
}

export!(reovim_stropt_copy_value, (original:*const u8, argument:*mut *mut u8, operation:i32, _flags:u32) -> *mut u8, h, {
    let mut source = *argument;
    let capacity = bytes(source).len() + 1 + if operation != 0 { bytes(original).len() + 1 } else { 0 };
    let result = ((*(*h.windows).values).malloc)(capacity).cast::<u8>();
    let mut destination = result;
    while !matches!(*source, 0 | b' ' | b'\t') {
        if *source == b'\\' && *source.add(1) != 0 { source = source.add(1); }
        let length = (h.cluster_length)(source).max(1) as usize;
        ptr::copy(source, destination, length);
        source = source.add(length);
        destination = destination.add(length);
    }
    *destination = 0;
    *argument = source;
    result
});

export!(reovim_option_expand, (index:i32, value:*const u8) -> *mut u8, h, {
    let option = option_ptr(h,index);
    let variable: *mut c_void = load(option, h.option_var);
    let default = field::<OptionValue>(option, h.option_default);
    if load::<u32>(option, h.option_flags) & 1 == 0
        || (load::<bool>(option, h.option_immutable) && variable == ptr::addr_of_mut!((*default).data).cast()) { return ptr::null_mut(); }
    let value = if value.is_null() { *variable.cast::<*const u8>() } else { value };
    unsafe extern "C" {
        fn strnlen(text: *const core::ffi::c_char, maximum: usize) -> usize;
        fn strcmp(left: *const u8, right: *const u8) -> i32;
    }
    if value.is_null() || strnlen(value.cast(), h.path_capacity.saturating_add(1)) > h.path_capacity {
        return ptr::null_mut();
    }
    let escape = variable == h.tags_global.cast() || variable == h.path_global.cast();
    let start = if variable == h.spell_suggest_global.cast() { c"file:".as_ptr().cast() } else { ptr::null() };
    (h.expand_environment)(value, h.name_buffer, h.path_capacity, escape, false, start);
    if strcmp(h.name_buffer, value) == 0 { ptr::null_mut() } else { h.name_buffer }
});

export!(reovim_stropt_expand_envvar, (index:i32, original:*const u8, value:*mut u8, operation:i32) -> *mut u8, h, {
    let expanded = reovim_option_expand(index, value, h);
    if expanded.is_null() { return value; }
    ((*(*h.windows).values).free)(value.cast());
    let mut capacity = (bytes(expanded).len() as u32).wrapping_add(1);
    if operation != 0 { capacity = capacity.wrapping_add(bytes(original).len() as u32).wrapping_add(1); }
    let result = ((*(*h.windows).values).malloc)(capacity as usize).cast::<u8>();
    move_option_string(result, expanded);
    result
});

export!(reovim_stropt_concat_with_comma, (original:*const u8, value:*mut u8, operation:i32, flags:u32) -> (), _h, {
    let comma = usize::from(flags & OPTION_COMMA != 0 && *original != 0 && *value != 0);
    let length;
    if operation == OP_ADD {
        let mut original_length = bytes(original).len();
        if comma != 0 && original_length > 1 && flags & OPTION_ONE_COMMA == OPTION_ONE_COMMA
            && *original.add(original_length - 1) == b',' && *original.add(original_length - 2) != b'\\' { original_length -= 1; }
        length = original_length;
        move_option_string(value.add(length + comma), value);
        ptr::copy(original, value, length);
    } else {
        length = bytes(value).len();
        move_option_string(value.add(length + comma), original);
    }
    if comma != 0 { *value.add(length) = b','; }
});

export!(reovim_stropt_remove_val, (original:*const u8, value:*mut u8, flags:u32, found:*const u8, length:i32) -> (), _h, {
    move_option_string(value, original);
    let mut found = found;
    let mut length = length as usize;
    if *found != 0 {
        if flags & OPTION_COMMA != 0 {
            if found == original { if *found.add(length) == b',' { length += 1; } }
            else { found = found.sub(1); length += 1; }
        }
        move_option_string(value.offset(found.offset_from(original)), found.add(length));
    }
});

export!(reovim_find_key_item, (source:*mut u8, key:*mut u8, key_length:isize, item_length:*mut isize) -> *mut u8, _h, {
    let mut position = source;
    while *position != 0 {
        let end = crate::text::reovim_text_find_nul(position, b',' as _);
        if bounded_string_equal(position, key, key_length as usize) {
            *item_length = end.offset_from(position);
            return position;
        }
        if *end == 0 { break; }
        position = end.add(1);
    }
    ptr::null_mut()
});

export!(reovim_remove_comma_item, (source:*const u8, item:*mut u8, length:isize) -> (), _h, {
    if *item.offset(length) == b',' { move_option_string(item, item.offset(length + 1)); }
    else if item.cast_const() > source && *item.sub(1) == b',' { move_option_string(item.sub(1), item.offset(length)); }
    else { *item = 0; }
});

export!(reovim_remove_key_item, (source:*mut u8, key:*mut u8, key_length:isize, skip:*const u8) -> (), h, {
    loop {
        let mut length = 0;
        let mut found = reovim_find_key_item(source, key, key_length, &mut length, h);
        if found.is_null() { break; }
        if found.cast_const() == skip {
            let mut next = found.offset(length);
            if *next == b',' { next = next.add(1); }
            found = reovim_find_key_item(next, key, key_length, &mut length, h);
            if found.is_null() { break; }
        }
        reovim_remove_comma_item(source, found, length, h);
    }
});

export!(reovim_append_item, (source:*mut u8, item:*mut u8, item_length:isize) -> (), _h, {
    let mut length = bytes(source).len();
    if length != 0 { *source.add(length) = b','; length += 1; }
    ptr::copy(item, source.add(length), item_length as usize);
    *source.add(length + item_length as usize) = 0;
});

export!(reovim_prepend_item, (source:*mut u8, item:*mut u8, item_length:isize) -> (), _h, {
    let length = bytes(source).len();
    let comma = usize::from(length != 0);
    ptr::copy(source, source.add(item_length as usize + comma), length + 1);
    ptr::copy(item, source, item_length as usize);
    if comma != 0 { *source.offset(item_length) = b','; }
});

export!(reovim_stropt_handle_keymatch, (original:*const u8, value:*mut u8, operation:i32, _flags:u32) -> bool, h, {
    if !bytes(value).iter().any(|&c| matches!(c, b':' | b',')) { return false; }
    let input = duplicate_option_text(h, bytes(value));
    move_option_string(value, original);
    let mut item = input;
    let mut remaining = bytes(input);
    loop {
        let separator = remaining.iter().position(|&c| c == b',');
        let length = separator.unwrap_or(remaining.len());
        if length != 0 {
            if let Some(colon) = remaining[..length].iter().position(|&c| c == b':') {
                let key_length = (colon + 1) as isize;
                if operation == OP_ADD || operation == OP_PREPEND {
                    let mut old_length = 0;
                    let found = reovim_find_key_item(value, item, key_length, &mut old_length, h);
                    if !found.is_null() && old_length == length as isize && bounded_string_equal(found, item, length) {
                        reovim_remove_key_item(value, item, key_length, found, h);
                    } else {
                        reovim_remove_key_item(value, item, key_length, ptr::null(), h);
                        if operation == OP_PREPEND { reovim_prepend_item(value, item, length as isize, h); }
                        else { reovim_append_item(value, item, length as isize, h); }
                    }
                } else if operation == OP_REMOVE { reovim_remove_key_item(value, item, key_length, ptr::null(), h); }
            } else if operation == OP_ADD || operation == OP_PREPEND {
                if reovim_find_dup_item(value, item, length, OPTION_COMMA, h).is_null() {
                    if operation == OP_PREPEND { reovim_prepend_item(value, item, length as isize, h); }
                    else { reovim_append_item(value, item, length as isize, h); }
                }
            } else if operation == OP_REMOVE {
                let found = reovim_find_dup_item(value, item, length, OPTION_COMMA, h).cast_mut();
                if !found.is_null() { reovim_remove_comma_item(value, found, length as isize, h); }
            }
        }
        let Some(separator) = separator else { break; };
        item = item.add(separator + 1);
        remaining = &remaining[separator + 1..];
    }
    ((*(*h.windows).values).free)(input.cast());
    true
});

export!(reovim_stropt_remove_dupflags, (value:*mut u8, flags:u32) -> (), _h, {
    if flags & OPTION_ONE_COMMA == 0 && bytes(value).is_ascii() {
        let length = bytes(value).len();
        let mut write = length;
        let mut seen = [0u64; 4];
        for read in (0..length).rev() {
            let flag = *value.add(read);
            let word = &mut seen[usize::from(flag / 64)];
            let mask = 1u64 << (flag % 64);
            if *word & mask == 0 {
                *word |= mask;
                write -= 1;
                *value.add(write) = flag;
            }
        }
        if write != 0 {
            ptr::copy(value.add(write), value, length - write + 1);
        }
        return;
    }
    // vim_strchr() takes a byte above 0x7f as a character, not as a byte.
    let skip = if flags & OPTION_ONE_COMMA != 0 { 2 } else { 1 };
    let mut position = value;
    while *position != 0 {
        if (skip == 1 || (*position != b',' && *position.add(1) == b','))
            && !crate::text_unicode::reovim_text_strchr(position.add(skip), i32::from(*position)).is_null() {
            move_option_string(position, position.add(skip));
        } else {
            position = position.add(1);
        }
    }
});

export!(reovim_stropt_get_newval, (_next:i32, index:i32, argument:*mut *mut u8, variable:*mut c_void, original:*const u8, operation:*mut i32, flags:u32) -> *mut u8, h, {
    let mut argument_value = (*argument).add(1);
    let mut op = *operation;
    let save = if variable == h.keyword_program.cast() && matches!(*argument_value, 0 | b' ') {
        let save = argument_value;
        argument_value = c":help".as_ptr().cast_mut().cast();
        save
    } else { ptr::null_mut() };
    let mut value = reovim_stropt_copy_value(original, &mut argument_value, op, flags, h);
    if op == 0 || flags & OPTION_COMMA != 0 { value = reovim_stropt_expand_envvar(index, original, value, op, h); }
    if !(flags & OPTION_COMMA != 0 && flags & OPTION_COLON != 0 && op != 0 && reovim_stropt_handle_keymatch(original, value, op, flags, h)) {
        let mut length = 0;
        let mut found = ptr::null();
        if op == OP_REMOVE || flags & OPTION_NO_DUP != 0 {
            length = bytes(value).len() as i32;
            found = reovim_find_dup_item(original, value, length as usize, flags, h);
            if (op == OP_ADD || op == OP_PREPEND) && !found.is_null() { op = 0; move_option_string(value, original); }
            if found.is_null() { found = original.add(bytes(original).len()); }
        }
        if op == OP_ADD || op == OP_PREPEND { reovim_stropt_concat_with_comma(original, value, op, flags, h); }
        else if op == OP_REMOVE { reovim_stropt_remove_val(original, value, flags, found, length, h); }
    }
    if flags & OPTION_FLAG_LIST != 0 { reovim_stropt_remove_dupflags(value, flags, h); }
    if !save.is_null() { argument_value = save; }
    *argument = argument_value;
    *operation = op;
    value
});

export!(reovim_get_op, (argument:*const u8) -> i32, _h, {
    if *argument != 0 && *argument.add(1) == b'=' {
        match *argument { b'+'=>OP_ADD, b'^'=>OP_PREPEND, b'-'=>OP_REMOVE, _=>0 }
    } else { 0 }
});
export!(reovim_get_option_prefix, (argument:*mut *mut u8) -> i32, _h, {
    let text = *argument;
    if *text == b'n' && *text.add(1) == b'o' { *argument = text.add(2); 0 }
    else if *text == b'i' && *text.add(1) == b'n' && *text.add(2) == b'v' { *argument = text.add(3); 2 }
    else { 1 }
});
export!(reovim_find_tty_option_end, (argument:*const u8) -> *const u8, _h, {
    let delimit = *argument == b'<';
    if !delimit && *argument != b't' { return ptr::null(); }
    if !delimit {
        if bounded_string_equal(argument, c"term".as_ptr().cast(), 5) { return argument.add(4); }
        if bounded_string_equal(argument, c"ttytype".as_ptr().cast(), 8) { return argument.add(7); }
    }
    let mut position = argument.add(usize::from(delimit));
    if *position == b't' && *position.add(1) == b'_' && *position.add(2) != 0 && *position.add(3) != 0 {
        position = position.add(4);
    } else if delimit {
        position = crate::text_unicode::reovim_text_strchr(position, i32::from(b'>'));
        if position.is_null() { return ptr::null(); }
    } else {
        return ptr::null();
    }
    if delimit {
        if *position != b'>' { return ptr::null(); }
        position = position.add(1);
    }
    position
});
export!(reovim_find_option_end, (argument:*const u8, index:*mut i32) -> *const u8, h, {
    let tty = reovim_find_tty_option_end(argument,h);
    if !tty.is_null() { *index = -1; return tty; }
    if !(*argument).is_ascii_alphabetic() { *index = -1; return ptr::null(); }
    let length = bytes(argument).iter().take_while(|c| c.is_ascii_alphabetic()).count();
    *index = (h.find_option_name)(argument,length);
    argument.add(length)
});

unsafe fn global_local_option(h: &OptionHost, index: i32) -> bool {
    unsafe { index != -1 && !load::<u8>(option_ptr(h, index), h.option_scopes).is_power_of_two() }
}
export!(reovim_get_option_unset_value, (index:i32) -> OptionValue, h, {
    debug_assert_ne!(index,-1);
    if global_local_option(h,index) {
        if load::<i32>(option_ptr(h,index),h.option_type) == 2 {
            return OptionValue{kind:2,data:OptionData{string:OptionString{data:c"".as_ptr().cast_mut().cast(),size:0}}};
        }
        if [h.autocomplete_index,h.autoread_index,h.fsync_index].contains(&index) {
            return OptionValue{kind:0,data:OptionData{boolean:-1}};
        }
        let number = if index == h.scrolloff_index || index == h.sidescrolloff_index { -1 }
            else if index == h.undolevels_index { -123456 }
            else { std::process::abort() };
        return OptionValue{kind:1,data:OptionData{number}};
    }
    reovim_optval_from_varp(index,option_variable(h,index,1),h)
});
export!(reovim_is_option_local_value_unset, (index:i32) -> bool, h, {
    if !global_local_option(h,index) { return false; }
    let local = reovim_optval_from_varp(index,option_variable(h,index,2),h);
    reovim_optval_equal(local,reovim_get_option_unset_value(index,h),h)
});
export!(reovim_get_option_default, (index:i32, flags:i32) -> OptionValue, h, {
    let option = option_ptr(h,index);
    if index == h.modeline_index && (h.user_id)() == 0 { return OptionValue{kind:0,data:OptionData{boolean:0}}; }
    if flags & 2 != 0 && global_local_option(h,index) { return reovim_get_option_unset_value(index,h); }
    let default = load::<OptionValue>(option,h.option_default);
    if default.kind == 2 && load::<u32>(option,h.option_flags) & 2 == 0 {
        let expanded = reovim_option_expand(index,default.data.string.data,h);
        if !expanded.is_null() { return OptionValue{kind:2,data:OptionData{string:OptionString{data:expanded,size:bytes(expanded).len()}}}; }
    }
    default
});

export!(reovim_did_set_encoding, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    let variable = (*args).variable.cast::<*mut u8>();
    let global = reovim_get_varp_scope_from((h.option)((*args).index),1,buffer,ptr::null_mut(),h);
    if global == h.file_encoding.cast() {
        if load::<i32>(buffer,h.buffer_modifiable) == 0 && (*args).flags != 1 { return h.modifiable_error; }
        if bytes(*variable).contains(&b',') { return h.invalid_argument; }
        (h.redraw_titles)();
        (h.memline_flags)(buffer);
    }
    let canonical = (h.canon_encoding)(*variable);
    ((*(*h.windows).values).free)((*variable).cast());
    *variable = canonical;
    if variable == h.encoding {
        if bytes(*h.encoding) != b"utf-8" { return h.unsupported_option; }
        (h.reload_spell)();
    }
    ptr::null()
});

export!(reovim_did_set_keymap, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    let flags = (*args).flags;
    if !valid_option_name(option_text(args),c".-_".as_ptr().cast()) { return h.invalid_argument; }
    let secure = *h.secure;
    *h.secure.cast_mut() = 0;
    let result = (h.init_keymap)();
    *h.secure.cast_mut() = secure;
    (*args).value_checked = true;
    if result.is_null() {
        let insert = field::<i64>(buffer,h.buffer_insert_mode);
        let search = field::<i64>(buffer,h.buffer_search_mode);
        if *load::<*const u8>(buffer,h.buffer_keymap) != 0 {
            *insert = 1;
            if *search != -1 { *search = 1; }
        } else {
            if *insert == 1 { *insert = 0; }
            if *search == 1 { *search = -1; }
        }
        if flags & 2 == 0 { *h.insert_mode_global = *insert; *h.search_mode_global = *search; }
        (h.status_redraw_buffer)(buffer);
    }
    result
});

export!(reovim_did_set_background, (args:*mut OptionSet) -> *const u8, h, {
    let result = reovim_did_set_str_generic(args,h);
    if !result.is_null() { return result; }
    if *(*args).old.string.data == **h.background { return ptr::null(); }
    let dark = **h.background == b'd';
    (h.init_highlight)(false,false);
    if dark != (**h.background == b'd') && !(h.variable_value)(c"g:colors_name".as_ptr().cast()).is_null() {
        (h.unlet)(c"g:colors_name".as_ptr().cast(),12,true);
        free_option(h,*h.background);
        *h.background = duplicate_option_text(h,if dark { b"dark" } else { b"light" });
        if (*h.background).is_null() { *h.background = h.empty; }
        (h.init_highlight)(false,false);
    }
    let w = &*h.windows;
    let mut buffer = *w.first_buffer;
    while !buffer.is_null() {
        let terminal: *mut c_void = load(buffer,h.buffer_terminal);
        if !terminal.is_null() { (h.terminal_theme)(terminal,dark); }
        buffer = load(buffer,w.buffer_next);
    }
    ptr::null()
});

export!(reovim_did_set_winhighlight, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    let target = if (*args).variable == field::<*mut u8>(window,h.window_highlight).cast() { window } else { ptr::null_mut() };
    if !reovim_parse_winhl_opt(option_text(args),target,h) { h.invalid_argument } else { ptr::null() }
});

export!(reovim_did_set_buftype, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    let window = (*args).window;
    let value: *mut u8 = load(buffer,h.buffer_type);
    let terminal: *mut c_void = load(buffer,h.buffer_terminal);
    if terminal.is_null() != (*value != b't') || string_flags(value,h.buffer_type_values,ptr::null_mut(),false) != 1 { return h.invalid_argument; }
    if *value == b'p' {
        let empty = OptionValue{kind:2,data:OptionData{string:OptionString{data:c"".as_ptr().cast_mut().cast(),size:0}}};
        reovim_set_option_direct(h.comments_index,empty,2,h.no_script_id,h);
        let mark = field::<c_void>(buffer,h.buffer_prompt_mark);
        let line = load::<i32>(buffer,(*h.windows).buf_lines);
        let column = load::<i32>(mark,h.mark_column);
        (h.free_filemark)(mark);
        *field::<i32>(mark,h.mark_line) = line;
        *field::<i32>(mark,h.mark_column) = column;
        *field::<i32>(mark,h.mark_column_add) = 0;
        *field::<i32>(mark,h.mark_number) = 0;
        *field::<u64>(mark,h.mark_timestamp) = ((*h.windows).current_time)() as u64;
        *field::<i32>(mark,h.mark_view_top) = h.max_line;
        *field::<i32>(mark,h.mark_view_skip) = 0;
        *field::<*mut c_void>(mark,h.mark_additional) = ptr::null_mut();
    }
    let w = &*h.windows;
    if load::<i32>(window,w.win_status_height) != 0 || crate::value::window::reovim_global_stl_height(h.windows) != 0 {
        *field::<bool>(window,w.win_redr_status) = true;
        (w.redraw_level)(window,10);
    }
    *field::<bool>(buffer,h.buffer_help) = *load::<*const u8>(buffer,h.buffer_type) == b'h';
    (h.redraw_titles)();
    ptr::null()
});

pub type OptionGetter = unsafe extern "C" fn(*mut c_void, i32) -> *mut u8;
#[repr(C)]
pub struct OptionExpand {
    pub variable: *mut u8,
    pub index: i32,
    pub value: *mut u8,
    pub append: bool,
    pub include_original: bool,
    pub regex: *mut c_void,
    pub context: *mut c_void,
    pub set_argument: *mut u8,
}

export!(reovim_expand_set_opt_string, (args:*mut OptionExpand, values:*const *const u8, count:usize, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let regex = (*args).regex;
    let include = (*args).include_original;
    let original = (*args).value;
    let output = ((*(*h.windows).values).malloc)((count+1)*size_of::<*mut u8>()).cast::<*mut u8>();
    *matches = output;
    let mut length = 0;
    if include && *original != 0 { *output.add(length) = duplicate_option_text(h,bytes(original)); length += 1; }
    let mut entry = values;
    while !(*entry).is_null() {
        let value = *entry;
        unsafe extern "C" {
            fn strcmp(left: *const u8, right: *const u8) -> i32;
        }
        if *value != 0 && !(include && *original != 0 && strcmp(value, original) == 0)
            && (h.regex_execute)(regex,value,0) != 0 {
            *output.add(length) = duplicate_option_text(h,bytes(value));
            length += 1;
        }
        entry = entry.add(1);
    }
    if length == 0 { ((*(*h.windows).values).free)(output.cast()); *matches = ptr::null_mut(); return 0; }
    *matches_count = length as i32;
    1
});
export!(reovim_expand_set_opt_callback, (context:*mut c_void, index:i32) -> *mut u8, h, {
    if index == 0 {
        if (*h.completion_original).is_null() { c"".as_ptr().cast_mut().cast() } else { *h.completion_original }
    } else { (*h.completion_getter).unwrap()(context,index-1) }
});
export!(reovim_expand_set_opt_generic, (args:*mut OptionExpand, getter:OptionGetter, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    *h.completion_original = if (*args).include_original { (*args).value } else { ptr::null_mut() };
    *h.completion_getter = Some(getter);
    (h.expand_generic)(c"".as_ptr().cast(),(*args).context,(*args).regex,matches,matches_count,h.completion_callback,false);
    *h.completion_original = ptr::null_mut();
    *h.completion_getter = None;
    1
});
export!(reovim_expand_set_opt_listflag, (args:*mut OptionExpand, flags:*mut u8, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let original = (*args).value;
    let command = (*args).set_argument;
    let append = (*args).append;
    let include = (*args).include_original && *original != 0;
    let flags = bytes(flags);
    let command = bytes(command);
    let original_flags = if append || include { bytes(original) } else { &[] };
    let count = flags.len();
    let output = ((*(*h.windows).values).malloc)((count+1)*size_of::<*mut u8>()).cast::<*mut u8>();
    *matches = output;
    let mut length = 0;
    if include { *output.add(length) = duplicate_option_text(h,original_flags); length += 1; }
    for &flag in flags {
        if append && original_flags.contains(&flag) { continue; }
        if !command.contains(&flag) {
            if include && original_flags == [flag] { continue; }
            *output.add(length) = duplicate_option_text(h,&[flag]);
            length += 1;
        }
    }
    if length == 0 { ((*(*h.windows).values).free)(output.cast()); *matches = ptr::null_mut(); return 0; }
    *matches_count = length as i32;
    1
});
export!(reovim_expand_set_chars_option, (args:*mut OptionExpand, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let variable = (*args).variable.cast::<*mut u8>();
    let list = variable == h.listchars || variable == field::<*mut u8>(*(*h.windows).current_win,h.window_listchars);
    reovim_expand_set_opt_generic(args,if list { h.listchars_name } else { h.fillchars_name },matches_count,matches,h)
});
export!(reovim_expand_set_diffopt, (args:*mut OptionExpand, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let pattern = load::<*const u8>((*args).context,h.expand_pattern);
    let start = (*args).set_argument;
    if pattern > start.cast_const() && *pattern.sub(1) == b':' {
        let offset = pattern.offset_from(start);
        if offset >= 10 && core::slice::from_raw_parts(pattern.sub(10),10) == b"algorithm:" {
            return reovim_expand_set_opt_string(args,h.diff_algorithm_values,h.diff_algorithm_values_count,matches_count,matches,h);
        }
        if offset >= 7 && core::slice::from_raw_parts(pattern.sub(7),7) == b"inline:" {
            return reovim_expand_set_opt_string(args,h.diff_inline_values,h.diff_inline_values_count,matches_count,matches,h);
        }
        return 0;
    }
    (h.expand_string_generic)(args,matches_count,matches)
});
export!(reovim_get_eventignore_name, (context:*mut c_void, index:i32) -> *mut u8, h, {
    let subtract = *load::<*const u8>(context,h.expand_pattern) == b'-';
    if !subtract && index == 0 { return c"all".as_ptr().cast_mut().cast(); }
    let name = (h.event_name)(context,index-1+i32::from(subtract),*h.expand_eiw);
    if name.is_null() { return ptr::null_mut(); }
    (h.format_event_name)(h.io_buffer,h.io_capacity,subtract,name);
    h.io_buffer
});
export!(reovim_did_set_statustabline_rulerformat, (args:*mut OptionSet, ruler:bool, column:bool) -> *const u8, h, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    if ruler { *h.ruler_width = 0; }
    else if column { *field::<i32>(window,h.window_nrwidth_lines) = 0; }
    let mut result = ptr::null();
    let mut value = *variable;
    let statusline = (*args).index == h.statusline_index;
    if statusline && ((*args).flags & 1 != 0 || (*args).flags & 2 == 0) && *value == 0 {
        ((*(*h.windows).values).free)((*variable).cast());
        let default = reovim_get_option_default((*args).index,(*args).flags,h);
        *variable = duplicate_option_text(h,bytes(default.data.string.data));
        value = *variable;
    }
    if statusline && !window.is_null() && load::<bool>(window,(*h.windows).win_floating) { (h.configure_float)(window); }
    if ruler && *value == b'%' {
        value = value.add(1);
        if *value == b'-' { value = value.add(1); }
        let width = (h.digits_int)(&mut value,true,0);
        if width != 0 && *value == b'(' {
            result = reovim_check_stl_option(*h.ruler_format,h);
            if result.is_null() { *h.ruler_width = width; }
            else if *(*variable).add(1) != b'!' { result = reovim_check_stl_option(*h.ruler_format,h); }
        } else if *(*variable).add(1) != b'!' { result = reovim_check_stl_option(*h.ruler_format,h); }
    } else if ruler || *value != b'%' || *value.add(1) != b'!' { result = reovim_check_stl_option(value,h); }
    if ruler && result.is_null() { (h.compute_columns)(); }
    result
});
export!(reovim_parse_border_opt, (value:*mut u8) -> bool, h, {
    let mut config = core::mem::MaybeUninit::<crate::api::win_config::Config>::uninit();
    (h.init_window_config)(config.as_mut_ptr().cast());
    let mut error = crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
    let result = crate::api::win_config::reovim_api_win_config_winborder(h.border_parser,config.as_mut_ptr(),value,&mut error);
    (h.clear_error)(&mut error);
    result
});
export!(reovim_did_set_winborder, (_args:*mut OptionSet) -> *const u8, h, {
    if reovim_parse_border_opt(*h.window_border,h) { ptr::null() } else { h.invalid_argument }
});
export!(reovim_did_set_pumborder, (_args:*mut OptionSet) -> *const u8, h, {
    if reovim_parse_border_opt(*h.popup_border,h) { ptr::null() } else { h.invalid_argument }
});

#[repr(C)]
pub struct LocalOptionField {
    pub owner: u8,
    pub condition: u8,
    pub offset: usize,
}
unsafe fn option_index(h: &OptionHost, option: *mut c_void) -> i32 {
    unsafe {
        (option
            .cast::<u8>()
            .offset_from(option_ptr(h, 0).cast::<u8>())
            / h.option_size as isize) as i32
    }
}
unsafe fn option_variable(h: &OptionHost, index: i32, flags: i32) -> *mut c_void {
    unsafe {
        option_scope_variable(
            h,
            option_ptr(h, index),
            flags,
            *(*h.windows).current_buf,
            *(*h.windows).current_win,
            Some(index),
        )
    }
}
unsafe fn local_option_pointer(
    h: &OptionHost,
    entry: &LocalOptionField,
    buffer: *mut c_void,
    window: *mut c_void,
) -> *mut c_void {
    unsafe {
        let object = match entry.owner {
            1 => buffer,
            2 => window,
            3 => load(window, (*h.windows).win_syntax),
            _ => return ptr::null_mut(),
        };
        field::<c_void>(object, entry.offset)
    }
}
unsafe fn option_single_scope(h: &OptionHost, index: i32, scope: u8) -> bool {
    unsafe { index != -1 && load::<u8>(option_ptr(h, index), h.option_scopes) == 1 << scope }
}
// Indexed internal consumers retain their index; pointer ABI callers recover it lazily.
#[inline(always)]
unsafe fn option_effective_variable(
    h: &OptionHost,
    option: *mut c_void,
    buffer: *mut c_void,
    window: *mut c_void,
    known_index: Option<i32>,
) -> *mut c_void {
    unsafe {
        let global: *mut c_void = load(option, h.option_var);
        let default = field::<OptionValue>(option, h.option_default);
        if (load::<bool>(option, h.option_immutable)
            && global == ptr::addr_of_mut!((*default).data).cast())
            || load::<u8>(option, h.option_scopes) == 1
        {
            return global;
        }
        let index = known_index.unwrap_or_else(|| option_index(h, option));
        let entry = &*h.local_option_fields.add(index as usize);
        let local = local_option_pointer(h, entry, buffer, window);
        if local.is_null() {
            (h.variable_error)();
            return field::<c_void>(buffer, h.buffer_wrapmargin);
        }
        let set = match entry.condition {
            0 => true,
            1 => *local.cast::<*const u8>().read() != 0,
            2 => local.cast::<i32>().read() >= 0,
            3 => local.cast::<i64>().read() >= 0,
            4 => local.cast::<i64>().read() != -123456,
            _ => unreachable!(),
        };
        if set { local } else { global }
    }
}
#[inline(always)]
unsafe fn option_scope_variable(
    h: &OptionHost,
    option: *mut c_void,
    flags: i32,
    buffer: *mut c_void,
    window: *mut c_void,
    known_index: Option<i32>,
) -> *mut c_void {
    unsafe {
        let scopes = load::<u8>(option, h.option_scopes);
        if flags & 1 != 0 && scopes != 1 {
            if scopes == 2 {
                return option_effective_variable(h, option, buffer, window, known_index)
                    .cast::<u8>()
                    .add(h.window_options_size)
                    .cast();
            }
            return load(option, h.option_var);
        }
        if flags & 2 != 0 && !scopes.is_power_of_two() {
            let index = known_index.unwrap_or_else(|| option_index(h, option));
            let entry = &*h.forced_local_option_fields.add(index as usize);
            let local = local_option_pointer(h, entry, buffer, window);
            if local.is_null() {
                std::process::abort();
            }
            return local;
        }
        option_effective_variable(h, option, buffer, window, known_index)
    }
}
export!(reovim_get_varp_from, (option:*mut c_void, buffer:*mut c_void, window:*mut c_void) -> *mut c_void, h, {
    option_effective_variable(h,option,buffer,window,None)
});
export!(reovim_get_varp_scope_from, (option:*mut c_void, flags:i32, buffer:*mut c_void, window:*mut c_void) -> *mut c_void, h, {
    option_scope_variable(h,option,flags,buffer,window,None)
});
export!(reovim_get_option_value, (index:i32, flags:i32) -> OptionValue, h, {
    if index == -1 { return OptionValue{kind:-1,data:OptionData{number:0}}; }
    let local = option_variable(h,index,flags);
    reovim_optval_copy(reovim_optval_from_varp(index,local,h),h)
});

export!(reovim_check_options, () -> (), h, {
    for index in 0..h.option_count {
        let option = option_ptr(h,index as i32);
        if load::<i32>(option,h.option_type) == 2 && !load::<*mut c_void>(option,h.option_var).is_null() {
            let value = reovim_get_varp_from(option,*(*h.windows).current_buf,*(*h.windows).current_win,h).cast::<*mut u8>();
            if (*value).is_null() { *value = h.empty; }
        }
    }
});
export!(reovim_validate_opt_idx, (window:*mut c_void, index:i32, option_flags:i32, flags:u32, prefix:i32, error:*mut *const u8) -> i32, h, {
    if load::<i32>(option_ptr(h,index),h.option_type) != 0 && prefix != 1 { *error = h.invalid_argument; return 0; }
    let window_local = option_single_scope(h,index,1);
    if option_flags & 8 != 0 && !window_local { return 0; }
    if option_flags & 16 != 0 && window_local { return 0; }
    if option_flags & 4 != 0 {
        if flags & (1<<14) != 0 { *error = (h.modeline_error)(); return 0; }
        if flags & (1<<23) != 0 && *h.modeline_expression == 0 { *error = (h.modeline_expression_error)(); return 0; }
        if load::<i32>(window,h.window_diff) != 0 && (index == h.foldmethod_index || index == h.wrap_index) { return 0; }
    }
    if *h.sandbox != 0 && flags & (1<<14) != 0 { *error = h.sandbox_error; return 0; }
    1
});
export!(reovim_check_redraw_for, (buffer:*mut c_void, window:*mut c_void, flags:u32) -> (), h, {
    let all = flags & ((1<<8)|(1<<9)) == ((1<<8)|(1<<9));
    let w = &*h.windows;
    if flags & (1<<7) != 0 || all { (w.status_redraw_all)(); }
    if flags & (1<<6) != 0 || all { *w.redraw_tabline = true; }
    if flags & ((1<<8)|(1<<9)) != 0 || all {
        if flags & (1<<22) != 0 { (w.redraw_level)(window,40); }
        else { h.changed_window_settings(window); }
    }
    if flags & (1<<9) != 0 { (h.redraw_buffer)(buffer,40); }
    if all { (h.all_redraw)(40); }
});
export!(reovim_insecure_flag, (window:*mut c_void, index:i32, flags:i32) -> *mut u32, h, {
    let table = if flags & 2 != 0 { debug_assert!(!window.is_null()); h.insecure_local_fields } else { h.insecure_global_fields };
    let entry = &*table.add(index as usize);
    if entry.owner == 0 { return field::<u32>(option_ptr(h,index),h.option_flags); }
    let buffer = if entry.owner == 1 { load(window,(*h.windows).win_buffer) } else { ptr::null_mut() };
    local_option_pointer(h,entry,buffer,window).cast()
});
export!(reovim_didset_window_options, (window:*mut c_void, valid_cursor:bool) -> (), h, {
    let w = &*h.windows;
    if load::<i32>(window,w.win_wrap) != 0 { *field::<i32>(window,w.win_leftcol) = 0; }
    else { *field::<i32>(window,w.win_skipcol) = 0; }
    h.check_colorcolumn(window);
    (h.briopt)(ptr::null_mut(),window);
    reovim_fill_culopt_flags(ptr::null_mut(),window,h);
    reovim_set_chars_option(window,load(window,h.window_fillchars),0,true,ptr::null_mut(),0,h);
    reovim_set_chars_option(window,load(window,h.window_listchars),1,true,ptr::null_mut(),0,h);
    reovim_parse_winhl_opt(ptr::null(),window,h);
    (h.check_blending)(window);
    crate::value::window::reovim_set_winbar_win(window,false,valid_cursor,h.windows);
    reovim_check_signcolumn(ptr::null_mut(),window,h);
    *field::<bool>(window,h.window_grid_blending) = load::<i64>(window,h.window_blend) > 0;
});
export!(reovim_didset_options2, () -> (), h, {
    (h.highlight_changed)();
    let w = &*h.windows;
    reovim_set_chars_option(*w.current_win,load(*w.current_win,h.window_fillchars),0,true,ptr::null_mut(),0,h);
    reovim_set_chars_option(*w.current_win,load(*w.current_win,h.window_listchars),1,true,ptr::null_mut(),0,h);
    (h.check_wildmode)();
    let buffer = *w.current_buf;
    let soft = field::<*mut i32>(buffer,h.buffer_soft_tabstops);
    ((*w.values).free)((*soft).cast());
    crate::regex::reovim_tabstop_set(load(buffer,h.buffer_soft_tabstop_text),soft,h.indent);
    let buffer = *w.current_buf;
    let hard = field::<*mut i32>(buffer,h.buffer_tabstops);
    ((*w.values).free)((*hard).cast());
    crate::regex::reovim_tabstop_set(load(buffer,h.buffer_tabstop_text),hard,h.indent);
});

export!(reovim_parse_winhl_opt, (value:*const u8, window:*mut c_void) -> bool, h, {
    let position = if !value.is_null() { value }
        else if !window.is_null() { load(window,h.window_highlight) }
        else { h.empty.cast_const() };
    if *position == 0 {
        if !window.is_null() && load::<i32>(window,h.window_winhl_namespace)>0
            && load::<i32>(window,h.window_highlight_namespace) == load::<i32>(window,h.window_winhl_namespace) {
            *field::<i32>(window,h.window_highlight_namespace) = 0;
            *field::<bool>(window,h.window_highlight_dirty) = true;
        }
        return true;
    }
    let mut namespace = 0;
    if !window.is_null() {
        if load::<i32>(window,h.window_winhl_namespace) == 0 {
            *field::<i32>(window,h.window_winhl_namespace) = (h.create_namespace)();
        } else {
            let provider = crate::decoration::reovim_get_decor_provider(load(window,h.window_winhl_namespace),true,h.providers);
            (*provider).hl_valid = (*provider).hl_valid.wrapping_add(1);
        }
        namespace = load(window,h.window_winhl_namespace);
        if load::<i32>(window,h.window_highlight_namespace) <= 0 { *field::<i32>(window,h.window_highlight_namespace) = namespace; }
    }
    let mut remaining = bytes(position);
    while !remaining.is_empty() {
        let Some(colon) = remaining.iter().position(|&c| c == b':') else { return false; };
        let targets = &remaining[colon+1..];
        let highlight = targets.as_ptr();
        let length = targets.iter().position(|&c| c == b',').unwrap_or(targets.len());
        let group = if length != 0 { crate::highlight_group::reovim_syn_check_group(highlight,length,h.highlight_groups) } else { -1 };
        if group == 0 { return false; }
        let link = if colon != 0 { crate::highlight_group::reovim_syn_check_group(remaining.as_ptr(),colon,h.highlight_groups) } else { 0 };
        if link == 0 { return false; }
        if !window.is_null() {
            let attributes = crate::highlight::HlAttrs { rgb_ae_attr:0x4000,cterm_ae_attr:0,rgb_fg_color:-1,rgb_bg_color:-1,rgb_sp_color:-1,cterm_fg_color:0,cterm_bg_color:0,hl_blend:-1,url:-1 };
            (h.define_highlight)(namespace,link,attributes,group);
        }
        remaining = targets.get(length+1..).unwrap_or_default();
    }
    if !window.is_null() { *field::<bool>(window,h.window_highlight_dirty) = true; }
    true
});

#[repr(C)]
pub struct NumberRule {
    pub kind: u8,
    pub minimum: i64,
    pub maximum: i64,
}
export!(reovim_check_num_option_bounds, (index:i32, value:*mut i64, error:*mut u8, capacity:usize) -> *const u8, h, {
    let w = &*h.windows;
    let mut result = ptr::null();
    if index == h.lines_index {
        if *w.full_screen {
            let minimum = crate::value::window::reovim_min_rows_for_all_tabpages(h.windows);
            if *value < i64::from(minimum) {
                (h.format_minimum)(error,capacity,true,minimum);
                result = error;
                *value = i64::from(minimum);
            }
        }
        *value = (*value).min(i32::MAX as i64);
    } else if index == h.columns_index {
        if *value < h.min_columns as i64 && *w.full_screen {
            (h.format_minimum)(error,capacity,false,h.min_columns);
            result = error;
            *value = h.min_columns as i64;
        }
        *value = (*value).min(i32::MAX as i64);
    } else if index == h.pumblend_index {
        *value = (*value).clamp(0,100);
    } else if index == h.scrolljump_index {
        if (*value < -100 || *value >= *h.screen_rows as i64) && *w.full_screen { result = h.scroll_error; *value = 1; }
    } else if index == h.scroll_index {
        let height = load::<i32>(*w.current_win,w.win_view_height) as i64;
        if (*value <= 0 || (*value > height && height > 0)) && *w.full_screen {
            if *value != 0 { result = h.scroll_error; }
            *value = h.default_scroll(*w.current_win);
        }
    }
    result
});
export!(reovim_validate_num_option, (index:i32, value:*mut i64, error:*mut u8, capacity:usize) -> *const u8, h, {
    let number = *value;
    if !(i32::MIN as i64..=i32::MAX as i64).contains(&number) { return h.invalid_argument; }
    let rule = &*h.number_rules.add(index as usize);
    match rule.kind {
        1=>{ if number < rule.minimum { return h.positive_error; }
            if number > rule.maximum { return h.invalid_argument; } },
        2=>{ if number < rule.minimum || number > rule.maximum { return h.invalid_argument; } },
        3=>return h.invalid_argument,
        4=>*value = rule.minimum,
        5=>{ if number == 0 { *value = 3; } else if number != 3 { return h.invalid_argument; } },
        6=>{ if number < 0 && *(*h.windows).full_screen { return h.positive_error; } },
        7=>{ if number < rule.minimum { return (h.quickfix_min_error)(); }
            if number > rule.maximum { return (h.quickfix_max_error)(); } },
        8=>{ if number < 1 { return h.positive_error; }
            if *h.min_height > number { return h.height_error; } },
        9=>{ if number < 0 { return h.positive_error; }
            if number > *h.desired_height { return h.height_error; } },
        10=>{ if number < 1 { return h.positive_error; }
            if *h.min_width > number { return h.width_error; } },
        11=>{ if number < 0 { return h.positive_error; }
            if number > *h.desired_width { return h.width_error; } },
        _=>{},
    }
    reovim_check_num_option_bounds(index,value,error,capacity,h)
});

export!(reovim_find_key_len, (argument:*const u8, length:usize, has_left:bool) -> i32, h, {
    if length >= 4 && *argument == b't' && *argument.add(1) == b'_' {
        if !has_left || *argument.add(4) == b'>' { -(*argument.add(2) as i32 + ((*argument.add(3) as i32)<<8)) } else { 0 }
    } else if has_left {
        let mut source = argument.sub(1);
        let mut modifiers = 0;
        let key = crate::keycodes::reovim_find_special_key(&mut source,length+1,&mut modifiers,0x0b,ptr::null_mut(),h.keys);
        if modifiers != 0 { 0 } else { key }
    } else { 0 }
});
export!(reovim_string_to_key, (argument:*mut u8) -> i32, h, {
    if *argument == b'<' && *argument.add(1) != 0 { return reovim_find_key_len(argument.add(1),bytes(argument).len(),true,h); }
    if *argument == b'^' && *argument.add(1) != 0 {
        let key = ((*argument.add(1)).to_ascii_uppercase() ^ 0x40) as i32;
        return if key == 0 { h.zero_key } else { key };
    }
    *argument as i32
});
export!(reovim_get_option_newval, (index:i32, flags:i32, prefix:i32, argument:*mut *mut u8, next:i32, operation:i32, option_flags:u32, variable:*mut c_void, _error:*mut u8, _capacity:usize, error_message:*mut *const u8) -> OptionValue, h, {
    debug_assert!(!variable.is_null());
    let option = option_ptr(h,index);
    let previous = reovim_optval_from_varp(index,if global_local_option(h,index) && flags & 2 != 0 {
        reovim_get_varp_from(option,*(*h.windows).current_buf,*(*h.windows).current_win,h)
    } else { variable },h);
    let nil = OptionValue{kind:-1,data:OptionData{number:0}};
    if next == b'&' as i32 { return reovim_optval_copy(reovim_get_option_default(index,1,h),h); }
    if next == b'<' as i32 {
        if global_local_option(h,index) && flags & 2 == 0 { reovim_set_option_value(index,reovim_get_option_unset_value(index,h),2,h); }
        return reovim_get_option_value(index,1,h);
    }
    match previous.kind {
        -1=>std::process::abort(),
        0=>{
            let boolean = if next == b'!' as i32 {
                match previous.data.boolean { -1=>-1,0=>1,1=>0,_=>unreachable!() }
            } else if prefix == 2 { variable.cast::<i32>().read() ^ 1 }
            else { i32::from(prefix != 0) };
            OptionValue{kind:0,data:OptionData{boolean}}
        },
        1=>{
            let source = (*argument).add(1);
            let old = previous.data.number;
            let mut number = 0;
            if (variable == h.wild_character.cast() || variable == h.wild_character_mapping.cast())
                && (*source == b'<' || *source == b'^' || (*source != 0 && matches!(*source.add(1),0|b' '|b'\t') && !(*source).is_ascii_digit())) {
                number = reovim_string_to_key(source,h) as i64;
                if number == 0 { *error_message = h.invalid_argument; return nil; }
            } else if *source == b'-' || (*source).is_ascii_digit() {
                let mut length = 0;
                crate::text::reovim_text_str2nr(source,ptr::null_mut(),&mut length,15,&mut number,ptr::null_mut(),0,true,ptr::null_mut());
                if length == 0 || !matches!(*source.add(length as usize),0|b' '|b'\t') { *error_message = (h.number_required_error)(); return nil; }
            } else { *error_message = (h.number_required_error)(); return nil; }
            number = match operation { OP_ADD=>old.wrapping_add(number), OP_PREPEND=>old.wrapping_mul(number), OP_REMOVE=>old.wrapping_sub(number), _=>number };
            OptionValue{kind:1,data:OptionData{number}}
        },
        2=>{
            let mut operation = operation;
            let text = reovim_stropt_get_newval(next,index,argument,variable,previous.data.string.data,&mut operation,option_flags,h);
            OptionValue{kind:2,data:OptionData{string:OptionString{data:text,size:bytes(text).len()}}}
        },
        _=>unreachable!(),
    }
});

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OptionContext {
    pub id: i32,
    pub sequence: i32,
    pub line: i32,
    pub channel: u64,
}
export!(reovim_set_option_sctx, (index:i32, flags:i32, context:OptionContext) -> (), h, {
    let mut context = context;
    let both = flags & 3 == 0;
    if flags & 4 == 0 { context.line = context.line.wrapping_add((h.sourcing_line)()); }
    (h.lua_set_context)(&mut context);
    let option = option_ptr(h,index);
    if both || flags & 1 != 0 || option_single_scope(h,index,0) { field::<OptionContext>(option,h.option_context).write(context); }
    if both || flags & 2 != 0 {
        let scopes = load::<u8>(option,h.option_scopes);
        let indices = field::<isize>(option,h.option_scope_indices);
        let w = &*h.windows;
        if scopes & 4 != 0 {
            field::<OptionContext>(*w.current_buf,h.buffer_script_contexts).offset(*indices.add(2)).write(context);
        } else if scopes & 2 != 0 {
            let scope_index = *indices.add(1);
            field::<OptionContext>(*w.current_win,h.window_script_contexts).offset(scope_index).write(context);
            if both { field::<OptionContext>(*w.current_win,h.window_all_script_contexts).offset(scope_index).write(context); }
        }
    }
});
export!(reovim_didset_options_sctx, (flags:i32, indices:*mut i32) -> (), h, {
    let mut indices = indices;
    while *indices != -1 {
        reovim_set_option_sctx(*indices,flags,*h.current_context,h);
        indices = indices.add(1);
    }
});
export!(reovim_do_syntax_autocmd, (buffer:*mut c_void, changed:bool) -> (), h, {
    *h.syntax_recursion += 1;
    *field::<i32>(buffer,h.buffer_flags) |= h.syn_set_flag;
    let name = load(buffer,h.buffer_syntax_option);
    let filename = load(buffer,(*h.windows).buf_fname);
    (h.autocommands)(h.syntax_event,name,filename,changed || *h.syntax_recursion == 1,buffer);
    *h.syntax_recursion -= 1;
});
export!(reovim_do_spelllang_source, (window:*mut c_void) -> (), h, {
    let syntax = load::<*mut c_void>(window,(*h.windows).win_syntax);
    let mut name = load::<*mut u8>(syntax,(*h.windows).syntax_spell_language);
    if bytes(name).starts_with(b"cjk,") { name = name.add(4); }
    let length = bytes(name).iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'-').count();
    if length != 0 {
        let mut output = [0u8;200];
        let mut position = 0;
        for part in [b"spell/".as_slice(),core::slice::from_raw_parts(name,length),b".*".as_slice()] {
            let copied = part.len().min(199-position);
            ptr::copy_nonoverlapping(part.as_ptr(),output.as_mut_ptr().add(position),copied);
            position += copied;
        }
        (h.source_runtime)(output.as_mut_ptr());
    }
});
export!(reovim_apply_optionset_autocmd, (index:i32, flags:i32, old:OptionValue, old_global:OptionValue, old_local:OptionValue, new:OptionValue, error:*const u8) -> (), h, {
    if *h.startup != 0 || !error.is_null() || *(h.get_vim_string)(h.option_type_var) != 0 { return; }
    let mut old_tv = (h.option_as_tv)(old,false);
    let mut global_tv = (h.option_as_tv)(old_global,false);
    let mut local_tv = (h.option_as_tv)(old_local,false);
    let mut new_tv = (h.option_as_tv)(new,false);
    (h.set_vim_value)(h.option_old_var,&mut old_tv);
    (h.set_vim_value)(h.option_new_var,&mut new_tv);
    let kind = if flags & 2 != 0 { b"local".as_slice() } else { b"global".as_slice() };
    (h.set_vim_string)(h.option_type_var,kind.as_ptr(),kind.len() as isize);
    if flags & 2 != 0 {
        (h.set_vim_string)(h.option_command_var,c"setlocal".as_ptr().cast(),8);
        (h.set_vim_value)(h.option_old_local_var,&mut old_tv);
    }
    if flags & 1 != 0 {
        (h.set_vim_string)(h.option_command_var,c"setglobal".as_ptr().cast(),9);
        (h.set_vim_value)(h.option_old_global_var,&mut old_tv);
    }
    if flags & 3 == 0 {
        (h.set_vim_string)(h.option_command_var,c"set".as_ptr().cast(),3);
        (h.set_vim_value)(h.option_old_local_var,&mut local_tv);
        (h.set_vim_value)(h.option_old_global_var,&mut global_tv);
    }
    if flags & 4 != 0 {
        (h.set_vim_string)(h.option_command_var,c"modeline".as_ptr().cast(),8);
        (h.set_vim_value)(h.option_old_local_var,&mut old_tv);
    }
    (h.autocommands)(h.optionset_event,load(option_ptr(h,index),h.option_name),ptr::null_mut(),false,ptr::null_mut());
    (h.reset_option_vars)();
});
export!(reovim_validate_option_value, (index:i32, new:*mut OptionValue, flags:i32, error:*mut u8, capacity:usize) -> *const u8, h, {
    if global_local_option(h,index) && flags & 2 != 0 && reovim_optval_equal(*new,reovim_get_option_unset_value(index,h),h) { return ptr::null(); }
    if (*new).kind == -1 {
        if flags == 1 { return (h.translate)(c"Cannot unset global option value".as_ptr().cast()); }
        *new = reovim_optval_copy(reovim_get_option_unset_value(index,h),h);
    } else if load::<i32>(option_ptr(h,index),h.option_type) != (*new).kind {
        let representation = reovim_optval_to_cstr(*new,h);
        let option = option_ptr(h,index);
        (h.format_type_error)(error,h.io_capacity,load(option,h.option_name),load(option,h.option_type),(*new).kind,representation);
        ((*(*h.windows).values).free)(representation.cast());
        return error;
    } else if (*new).kind == 1 { return reovim_validate_num_option(index,ptr::addr_of_mut!((*new).data.number),error,capacity,h); }
    ptr::null()
});
export!(reovim_did_set_option, (index:i32, variable:*mut c_void, old:OptionValue, new:OptionValue, flags:i32, script_id:i32, direct:bool, replaced:bool, error:*mut u8, capacity:usize) -> *const u8, h, {
    let option = option_ptr(h,index);
    let mut new = new;
    let mut result = ptr::null();
    let mut restore_chartab = false;
    let mut changed = false;
    let mut checked = false;
    let w = &*h.windows;
    let mut args = OptionSet{variable,index,flags,old:old.data,new:new.data,value_checked:false,value_changed:false,restore_chartab:false,error,error_capacity:capacity,window:*w.current_win,buffer:*w.current_buf};
    if direct {} else if load::<bool>(option,h.option_immutable) && !reovim_optval_equal(old,new,h) { result = h.unsupported_option; }
    else if (*h.secure != 0 || *h.sandbox != 0) && load::<u32>(option,h.option_flags) & (1<<14) != 0 { result = h.secure_error; }
    else if new.kind == 2 && reovim_check_illegal_path_names(*variable.cast::<*mut u8>(),load(option,h.option_flags),h) { result = h.invalid_argument; }
    else if let Some(callback) = load::<Option<unsafe extern "C" fn(*mut OptionSet)->*const u8>>(option,h.option_set_callback) {
        result = callback(&mut args);
        changed = args.value_changed;
        checked = args.value_checked;
        restore_chartab = args.restore_chartab;
    }
    if !result.is_null() {
        reovim_set_option_varp(index,variable,old,true,h);
        if restore_chartab { (h.buffer_chartab)(*w.current_buf,true); }
        return result;
    }
    new = reovim_optval_from_varp(index,variable,h);
    if script_id != h.no_script_id {
        let context = if script_id == 0 { *h.current_context } else { OptionContext{id:script_id,sequence:0,line:0,channel:0} };
        reovim_set_option_sctx(index,flags,context,h);
    }
    reovim_optval_free(old,h);
    let both = flags & 3 == 0;
    if both {
        if global_local_option(h,index) {
            let local = option_variable(h,index,2);
            let unset = reovim_get_option_unset_value(index,h);
            reovim_set_option_varp(index,local,reovim_optval_copy(unset,h),true,h);
        } else {
            let global = option_variable(h,index,1);
            reovim_set_option_varp(index,global,reovim_optval_copy(new,h),true,h);
        }
    }
    if direct { return result; }
    if variable == field::<*mut u8>(*w.current_buf,h.buffer_syntax_option).cast() {
        reovim_do_syntax_autocmd(*w.current_buf,changed,h);
    } else if variable == field::<*mut u8>(*w.current_buf,h.buffer_filetype).cast() {
        if flags & 4 == 0 || changed { (h.filetype_autocommands)(*w.current_buf,changed); }
    } else if variable == field::<*mut u8>(load(*w.current_win,w.win_syntax),w.syntax_spell_language).cast() {
        reovim_do_spelllang_source(*w.current_win,h);
    }
    (h.compute_columns)();
    if variable == h.mouse_option.cast() { h.set_mouse(); }
    else if (variable == h.formatlist_global.cast() || variable == field::<*mut u8>(*w.current_buf,h.buffer_formatlist).cast()) && load::<i32>(*w.current_win,h.window_briopt_list) != 0 { (h.all_redraw)(40); }
    else if variable == h.winbar_global.cast() || variable == field::<*mut u8>(*w.current_win,h.window_winbar).cast() { h.set_winbar(true); }
    let option_flags = load::<u32>(option,h.option_flags);
    if load::<i32>(*w.current_win,w.win_curswant) != h.max_column && option_flags & ((1<<20)|(1<<8)|(1<<9)) != 0 && option_flags & (1<<22) == 0 {
        *field::<bool>(*w.current_win,w.win_set_curswant) = true;
    }
    reovim_check_redraw_for(*w.current_buf,*w.current_win,option_flags,h);
    if result.is_null() {
        *field::<u32>(option,h.option_flags) |= 1<<3;
        let primary = reovim_insecure_flag(*w.current_win,index,flags,h);
        let local = if both { reovim_insecure_flag(*w.current_win,index,2,h) } else { ptr::null_mut() };
        if !checked && (*h.secure != 0 || *h.sandbox != 0 || flags & 4 != 0) {
            *primary |= 1<<18;
            if !local.is_null() { *local |= 1<<18; }
        } else if replaced {
            *primary &= !(1<<18);
            if !local.is_null() { *local &= !(1<<18); }
        }
    }
    result
});
export!(reovim_set_option, (index:i32, value:OptionValue, flags:i32, script_id:i32, direct:bool, replaced:bool, error:*mut u8, capacity:usize) -> *const u8, h, {
    debug_assert_ne!(index,-1);
    let mut value = value;
    if !direct {
        let result = reovim_validate_option_value(index,&mut value,flags,error,capacity,h);
        if !result.is_null() { reovim_optval_free(value,h); return result; }
    }
    let option = option_ptr(h,index);
    let both = flags & 3 == 0;
    let unset = reovim_is_option_local_value_unset(index,h);
    let variable = if both && global_local_option(h,index) { load(option,h.option_var) } else { option_variable(h,index,flags) };
    let local = option_variable(h,index,2);
    let global = option_variable(h,index,1);
    let old = reovim_optval_from_varp(index,variable,h);
    let old_global = reovim_optval_from_varp(index,global,h);
    let old_local = if unset { old_global } else { reovim_optval_from_varp(index,local,h) };
    let used = if flags & 2 != 0 && unset { reovim_optval_from_varp(index,reovim_get_varp_from(option,*(*h.windows).current_buf,*(*h.windows).current_win,h),h) } else { old };
    let saved_used = reovim_optval_copy(used,h);
    let saved_global = reovim_optval_copy(old_global,h);
    let saved_local = reovim_optval_copy(old_local,h);
    let saved_new = reovim_optval_copy(value,h);
    let insecure = reovim_insecure_flag(*(*h.windows).current_win,index,flags,h);
    let saved_secure = *h.secure;
    if flags & 4 != 0 || *h.sandbox != 0 || (!replaced && *insecure & (1<<18) != 0) { *h.secure.cast_mut() = 1; }
    reovim_set_option_varp(index,variable,value,false,h);
    let result = reovim_did_set_option(index,variable,old,value,flags,script_id,direct,replaced,error,capacity,h);
    *h.secure.cast_mut() = saved_secure;
    if result.is_null() && !direct {
        if *h.startup == 0 { reovim_apply_optionset_autocmd(index,flags,saved_used,saved_global,saved_local,saved_new,result,h); }
        if load::<u32>(option,h.option_flags) & (1<<5) != 0 {
            let name = load::<*mut u8>(option,h.option_name);
            (h.ui_option_set)(OptionString{data:name,size:bytes(name).len()},reovim_optval_as_object(saved_new,h));
        }
    }
    reovim_optval_free(saved_used,h);
    reovim_optval_free(saved_local,h);
    reovim_optval_free(saved_global,h);
    reovim_optval_free(saved_new,h);
    result
});
export!(reovim_set_option_value, (index:i32, value:OptionValue, flags:i32) -> *const u8, h, {
    debug_assert_ne!(index,-1);
    if *h.sandbox > 0 && load::<u32>(option_ptr(h,index),h.option_flags) & (1<<14) != 0 { return (h.translate)(h.sandbox_error); }
    reovim_set_option(index,reovim_optval_copy(value,h),flags,0,false,true,h.set_value_error,h.io_capacity,h)
});
export!(reovim_set_option_direct, (index:i32, value:OptionValue, flags:i32, script_id:i32) -> (), h, {
    let option = option_ptr(h,index);
    let default = field::<OptionValue>(option,h.option_default);
    if load::<bool>(option,h.option_immutable) && load::<*mut c_void>(option,h.option_var) == ptr::addr_of_mut!((*default).data).cast() { return; }
    let result = reovim_set_option(index,reovim_optval_copy(value,h),flags,script_id,true,true,h.set_direct_error,h.io_capacity,h);
    debug_assert!(result.is_null());
});
export!(reovim_set_option_default, (index:i32, flags:i32) -> (), h, {
    let both=flags&3==0;
    let value=reovim_get_option_default(index,flags,h);
    reovim_set_option_direct(index,value,flags,(*h.current_context).id,h);
    if index==h.scroll_index {
        crate::value::window::reovim_win_comp_scroll(*(*h.windows).current_win,h.windows);
    }
    let flag=reovim_insecure_flag(*(*h.windows).current_win,index,flags,h);
    *flag &= !(1<<18);
    if both {
        let flag=reovim_insecure_flag(*(*h.windows).current_win,index,2,h);
        *flag &= !(1<<18);
    }
});
export!(reovim_set_options_default, (flags:i32) -> (), h, {
    for index in 0..h.option_count as i32 {
        if load::<u32>(option_ptr(h,index),h.option_flags)&(1<<2)==0 {
            reovim_set_option_default(index,flags,h);
        }
    }
    let w=&*h.windows;
    let mut tab= *w.first_tab;
    while !tab.is_null() {
        let mut window=if tab== *w.current_tab { *w.first_win }else{load(tab,w.tab_first)};
        while !window.is_null() {
            crate::value::window::reovim_win_comp_scroll(window,h.windows);
            window=load(window,w.win_next);
        }
        tab=load(tab,w.tab_next);
    }
    (h.parse_cino)(*w.current_buf);
});

export!(reovim_set_option_direct_for, (index:i32, value:OptionValue, flags:i32, script_id:i32, scope:i32, from:*mut c_void) -> (), h, {
    let w = &*h.windows;
    let saved_buffer = *w.current_buf;
    let saved_window = *w.current_win;
    match scope { 0=>{},1=>{ *w.current_win = from; *w.current_buf = load(from,w.win_buffer); },2=>*w.current_buf = from,_=>unreachable!() }
    reovim_set_option_direct(index,value,flags,script_id,h);
    *w.current_win = saved_window;
    *w.current_buf = saved_buffer;
});
export!(reovim_set_option_value_handle_tty, (name:*const u8, index:i32, value:OptionValue, flags:i32) -> *const u8, h, {
    if index == -1 {
        if (h.is_tty)(name) { return ptr::null(); }
        (h.format_unknown_option)(h.set_tty_error,h.io_capacity,name);
        return h.set_tty_error;
    }
    reovim_set_option_value(index,value,flags,h)
});
export!(reovim_set_option_value_give_err, (index:i32, value:OptionValue, flags:i32) -> (), h, {
    let error = reovim_set_option_value(index,value,flags,h);
    if !error.is_null() { (h.error_message)(error); }
});

#[repr(C)]
pub struct OptionCopyField {
    pub offset: usize,
    pub size: usize,
    pub kind: u8,
}
export!(reovim_copy_option_val, (value:*const u8) -> *mut u8, h, {
    if value.is_null() || value == h.empty.cast_const() { value.cast_mut() } else { duplicate_option_text(h,bytes(value)) }
});
export!(reovim_check_winopt, (options:*mut c_void) -> (), h, {
    for index in 0..h.window_string_count {
        let value = field::<*mut u8>(options,*h.window_string_fields.add(index));
        if (*value).is_null() { *value = h.empty; }
    }
});
export!(reovim_clear_winopt, (options:*mut c_void) -> (), h, {
    for index in 0..h.window_string_count { reovim_clear_string_option(field(options,*h.window_string_fields.add(index)),h); }
});
export!(reovim_copy_winopt, (from:*mut c_void, to:*mut c_void) -> (), h, {
    for index in 0..h.window_copy_count {
        let entry = &*h.window_copy_fields.add(index);
        let source = field::<u8>(from,entry.offset);
        let destination = field::<u8>(to,entry.offset);
        match entry.kind {
            0=>ptr::copy(source,destination,entry.size),
            1=>destination.cast::<*mut u8>().write(reovim_copy_option_val(source.cast::<*const u8>().read(),h)),
            2=>{
                let value = if load::<i32>(from,h.window_option_diff_saved) != 0 {
                    let source = source.cast::<*const u8>().read();
                    if source.is_null() { ptr::null_mut() } else { duplicate_option_text(h,bytes(source)) }
                } else { h.empty };
                destination.cast::<*mut u8>().write(value);
            },
            _=>unreachable!(),
        }
    }
    reovim_check_winopt(to,h);
});
export!(reovim_vimrc_found, (filename:*mut u8, environment:*mut u8) -> (), h, {
    if filename.is_null() || environment.is_null() { return; }
    let value = (h.environment_value)(environment);
    if value.is_null() {
        let name = (h.full_filename)(filename,false);
        if !name.is_null() {
            (h.set_environment)(environment,name,1);
            ((*(*h.windows).values).free)(name.cast());
        }
    } else { ((*(*h.windows).values).free)(value.cast()); }
});
export!(reovim_did_set_xhistory, (args:*mut OptionSet) -> *const u8, h, {
    let variable = (*args).variable.cast::<i64>();
    if variable == h.quickfix_history { (h.resize_quickfix)(*h.quickfix_history as i32); }
    else { (h.resize_location)((*args).window,*variable as i32); }
    ptr::null()
});
export!(reovim_option_set_callback_func, (value:*mut u8, callback:*mut crate::value::Callback) -> i32, h, {

    if value.is_null() || *value == 0 { (h.callback_free)(callback); return 1; }
    let w = &*h.windows;
    let tv = if *value == b'{' || bytes(value).starts_with(b"function(") || bytes(value).starts_with(b"funcref(") {
        let tv = (h.eval_expression)(value);
        if tv.is_null() { return 0; }
        tv
    } else {
        let tv = ((*w.values).calloc)(1,size_of::<crate::value::Value>()).cast::<crate::value::Value>();
        (*tv).kind = 2;
        (*tv).data.string = duplicate_option_text(h,bytes(value));
        tv
    };
    let mut parsed = core::mem::MaybeUninit::<crate::value::Callback>::uninit();
    if !(h.callback_from_value)(parsed.as_mut_ptr(),tv) || (*parsed.as_ptr()).kind == 0 {
        crate::value::reovim_tv_free(w.values,tv);
        return 0;
    }
    (h.callback_free)(callback);
    callback.write(parsed.assume_init());
    crate::value::reovim_tv_free(w.values,tv);
    1
});

export!(reovim_did_set_laststatus, (args:*mut OptionSet) -> *const u8, h, {
    let old = (*args).old.number;
    let new = (*args).new.number;
    let w = &*h.windows;
    if new == 3 && old != 3 {
        crate::value::window::reovim_frame_new_height(*w.topframe,load::<i32>(*w.topframe,w.frame_height)-h.status_height,false,false,false,h.windows);
        crate::value::window::reovim_win_comp_pos(h.windows);
        *w.clear_cmdline = true;
    }
    if old == 3 && new != 3 {
        crate::value::window::reovim_frame_new_height(*w.topframe,load::<i32>(*w.topframe,w.frame_height)+h.status_height,false,false,false,h.windows);
        crate::value::window::reovim_win_comp_pos(h.windows);
    }
    (h.status_redraw)();
    crate::value::window::reovim_last_status(false,h.windows);
    crate::value::window::reovim_win_float_update_statusline(w);
    ptr::null()
});
export!(reovim_did_set_cmdheight, (args:*mut OptionSet) -> *const u8, h, {
    let w = &*h.windows;
    let maximum = *w.rows as i64 - h.minimum_rows(*w.current_tab) as i64 + 1;
    if *w.command_height > maximum { *w.command_height.cast_mut() = *w.rows as i64 - h.minimum_rows(*w.current_tab) as i64 + 1; }
    if (*w.command_height != (*args).old.number
        || (crate::value::window::reovim_tabline_height(h.windows)+crate::value::window::reovim_global_stl_height(h.windows)+load::<i32>(*w.topframe,w.frame_height)) as i64 != *w.rows as i64 - *w.command_height)
        && *w.full_screen { h.command_height(); }
    ptr::null()
});
export!(reovim_did_set_lines_or_columns, (args:*mut OptionSet) -> *const u8, h, {
    let w = &*h.windows;
    if *h.screen_lines != *w.rows as i64 || *h.screen_columns != *w.columns as i64 {
        if *h.updating_screen {
            reovim_set_option_varp((*args).index,(*args).variable,OptionValue{kind:1,data:(*args).old},false,h);
        } else if *w.full_screen { (h.screen_resize)(*h.screen_columns as i32,*h.screen_lines as i32); }
        else {
            *w.rows.cast_mut() = *h.screen_lines as i32;
            *w.columns.cast_mut() = *h.screen_columns as i32;
            (h.check_screen_size)();
            let new_row = (*w.rows as i64 - (*w.command_height).max(1)) as i32;
            if *w.cmdline_row > new_row && *w.rows as i64 > *w.command_height {
                debug_assert!(*w.command_height >= 0);
                *w.cmdline_row = new_row;
            }
        }
        if *h.window_lines >= *w.rows as i64 || load::<u32>(option_ptr(h,h.window_index),h.option_flags) & (1<<3) == 0 { *h.window_lines = *w.rows as i64 - 1; }
    }
    if *h.scroll_jump >= *w.rows as i64 && *w.full_screen { *h.scroll_jump = (*w.rows / 2) as i64; }
    ptr::null()
});
export!(reovim_did_set_undofile, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    if load::<i32>(buffer,h.buffer_undo_file) == 0 && *h.undo_file == 0 { return ptr::null(); }
    let w = &*h.windows;
    let mut hash = [0u8;32];
    let mut candidate = *w.first_buffer;
    while !candidate.is_null() {
        if (candidate == buffer || (*args).flags & 1 != 0 || (*args).flags == 0)
            && !(w.buffer_changed)(candidate) && !load::<*mut c_void>(candidate,w.buffer_memfile).is_null() {
            (h.undo_hash)(candidate,hash.as_mut_ptr());
            (h.read_undo)(ptr::null_mut(),hash.as_ptr(),load(candidate,w.buf_fname));
        }
        candidate = load(candidate,w.buffer_next);
    }
    ptr::null()
});

unsafe fn api_option_string(text: *mut u8) -> crate::decoration::ApiString {
    unsafe {
        crate::decoration::ApiString {
            data: text,
            size: if text.is_null() { 0 } else { bytes(text).len() },
        }
    }
}
unsafe fn api_option_string_object(text: *const u8) -> crate::decoration::ApiObject {
    unsafe {
        crate::decoration::ApiObject {
            kind: 4,
            data: crate::decoration::ApiData {
                string: api_option_string(text.cast_mut()),
            },
        }
    }
}
fn api_option_bool(value: bool) -> crate::decoration::ApiObject {
    crate::decoration::ApiObject {
        kind: 1,
        data: crate::decoration::ApiData { boolean: value },
    }
}
fn api_option_number(value: i64) -> crate::decoration::ApiObject {
    crate::decoration::ApiObject {
        kind: 2,
        data: crate::decoration::ApiData { integer: value },
    }
}
fn option_type_name(kind: i32) -> *const u8 {
    match kind {
        -1 => c"nil".as_ptr().cast(),
        0 => c"boolean".as_ptr().cast(),
        1 => c"number".as_ptr().cast(),
        2 => c"string".as_ptr().cast(),
        _ => unreachable!(),
    }
}
export!(reovim_vimoption2dict, (option:*mut c_void, flags:i32, buffer:*mut c_void, window:*mut c_void, arena:*mut c_void) -> crate::decoration::ApiDict, h, {
    let index = option_index(h,option);
    let mut dict = (h.arena_dict)(arena,13);
    let scopes = load::<u8>(option,h.option_scopes);
    let scope = if scopes & 4 != 0 { c"buf".as_ptr().cast() } else if scopes & 2 != 0 { c"win".as_ptr().cast() } else { c"global".as_ptr().cast() };
    let option_flags = load::<u32>(option,h.option_flags);
    let mut context = OptionContext{id:0,sequence:0,line:0,channel:0};
    if flags == 1 { context = load(option,h.option_context); }
    else {
        let indices = field::<isize>(option,h.option_scope_indices);
        if scopes & 4 != 0 { context = field::<OptionContext>(buffer,h.buffer_script_contexts).offset(*indices.add(2)).read(); }
        if scopes & 2 != 0 { context = field::<OptionContext>(window,h.window_script_contexts).offset(*indices.add(1)).read(); }
        if flags != 2 && context.id == 0 { context = load(option,h.option_context); }
    }
    let entries = [
        (c"name",api_option_string_object(load(option,h.option_name))),
        (c"shortname",api_option_string_object(load(option,h.option_shortname))),
        (c"scope",api_option_string_object(scope)),
        (c"global_local",api_option_bool(global_local_option(h,index))),
        (c"commalist",api_option_bool(option_flags & OPTION_COMMA != 0)),
        (c"flaglist",api_option_bool(option_flags & OPTION_FLAG_LIST != 0)),
        (c"was_set",api_option_bool(option_flags & (1<<3) != 0)),
        (c"last_set_sid",api_option_number(context.id as i64)),
        (c"last_set_linenr",api_option_number(context.line as i64)),
        (c"last_set_chan",api_option_number(context.channel as i64)),
        (c"type",api_option_string_object(option_type_name(load(option,h.option_type)))),
        (c"default",reovim_optval_as_object(load(option,h.option_default),h)),
        (c"allows_duplicates",api_option_bool(option_flags & OPTION_NO_DUP == 0)),
    ];
    debug_assert!(dict.capacity>=entries.len());
    for (index,(key,value)) in entries.into_iter().enumerate() {
        dict.items.add(index).write(crate::decoration::ApiPair{key:crate::decoration::ApiString{data:key.as_ptr().cast_mut().cast(),size:key.to_bytes().len()},value});
    }
    dict.size = 13;
    dict
});
export!(reovim_get_vimoption, (name:OptionString, flags:i32, buffer:*mut c_void, window:*mut c_void, arena:*mut c_void, error:*mut crate::decoration::ApiError) -> crate::decoration::ApiDict, h, {

    let index = (h.find_option_name)(name.data,name.size);
    if index == -1 { (h.invalid_option_name)(error,name.data); return crate::decoration::ApiDict{size:0,capacity:0,items:ptr::null_mut()}; }
    reovim_vimoption2dict(option_ptr(h,index),flags,buffer,window,arena,h)
});
export!(reovim_get_all_vimoptions, (arena:*mut c_void) -> crate::decoration::ApiDict, h, {
    let mut dict = (h.arena_dict)(arena,h.option_count);
    let w = &*h.windows;
    debug_assert!(dict.capacity>=h.option_count);
    for index in 0..h.option_count {
        let option = option_ptr(h,index as i32);
        let value = reovim_vimoption2dict(option,1,*w.current_buf,*w.current_win,arena,h);
        let key = api_option_string(load(option,h.option_name));
        dict.items.add(index).write(crate::decoration::ApiPair{key,value:crate::decoration::ApiObject{kind:6,data:crate::decoration::ApiData{dict:value}}});
    }
    dict.size = h.option_count;
    dict
});
export!(reovim_optval_default, (index:i32, variable:*mut c_void) -> i32, h, {
    let option = option_ptr(h,index);
    let default = field::<OptionValue>(option,h.option_default);
    if load::<bool>(option,h.option_immutable) && load::<*mut c_void>(option,h.option_var) == ptr::addr_of_mut!((*default).data).cast() { return 1; }
    i32::from(reovim_optval_equal(reovim_optval_from_varp(index,variable,h),*default,h))
});
export!(reovim_ui_refresh_options, () -> (), h, {
    for index in 0..h.option_count {
        let option = option_ptr(h,index as i32);
        if load::<u32>(option,h.option_flags) & (1<<5) == 0 { continue; }
        let name = load::<*mut u8>(option,h.option_name);
        let value = reovim_optval_as_object(reovim_optval_from_varp(index as i32,load(option,h.option_var),h),h);
        (h.ui_option_set)(OptionString{data:name,size:bytes(name).len()},value);
    }
    if !(*h.mouse_option).is_null() { h.set_mouse(); }
});
export!(reovim_wc_use_keyname, (variable:*const c_void, character:*mut i64) -> i32, h, {
    if variable == h.wild_character.cast() || variable == h.wild_character_mapping.cast() {
        *character = *variable.cast::<i64>();
        if *character<0 || crate::keycodes::reovim_find_special_key_in_table(*character as i32,h.keys)>=0 { return 1; }
    }
    0
});

export!(reovim_get_winbuf_options, (buffer_options:i32) -> *mut crate::value::Dict, h, {
    let w = &*h.windows;
    let dict = crate::value::reovim_tv_dict_alloc(w.values);
    for index in 0..h.option_count {
        let option = option_ptr(h,index as i32);
        let scopes = load::<u8>(option,h.option_scopes);
        if (buffer_options != 0 && scopes & 4 != 0) || (buffer_options == 0 && scopes & 2 != 0) {
            let variable = reovim_get_varp_from(option,*w.current_buf,*w.current_win,h);
            if !variable.is_null() {
                let value = (h.option_as_tv)(reovim_optval_from_varp(index as i32,variable,h),true);
                let name = load::<*mut u8>(option,h.option_name);
                crate::value::reovim_tv_dict_add_tv(w.values,dict,name,bytes(name).len(),&value);
            }
        }
    }
    dict
});

#[repr(C)]
pub struct OptionCompletionState {
    pub index: *mut i32,
    pub start_column: *mut i32,
    pub flags: *mut i32,
    pub append: *mut bool,
    pub name: *mut u8,
}
export!(reovim_escape_option_str_cmdline, (value:*mut u8) -> *mut u8, h, {
    crate::text_unicode::reovim_text_escape(value,*h.escape_characters,92,false,h.escape_remove,h.grapheme_break,*h.arabic_shape!=0 && *h.terminal_bidi==0,h.string_allocate)
});
unsafe fn copy_option_buffer(destination: *mut u8, source: *const u8, capacity: usize) {
    unsafe {
        if capacity == 0 {
            return;
        }
        let length = bytes(source).len().min(capacity - 1);
        ptr::copy(source, destination, length);
        *destination.add(length) = 0;
    }
}
export!(reovim_option_value2string, (option:*mut c_void, flags:i32) -> (), h, {
    let index = option_index(h,option);
    let variable = option_variable(h,index,flags);
    debug_assert!(!variable.is_null());
    if load::<i32>(option,h.option_type) == 1 {
        let mut character = 0;
        if reovim_wc_use_keyname(variable,&mut character,h) != 0 {
            let name = crate::keycodes::reovim_get_special_key_name(character as i32,0,h.keys);
            copy_option_buffer(h.name_buffer,name,h.path_capacity);
        } else if character != 0 {
            copy_option_buffer(h.name_buffer,(h.trans_character)(character as i32),h.path_capacity);
        } else { (h.format_number)(h.name_buffer,h.path_capacity,*variable.cast::<i64>()); }
    } else {
        let value = *variable.cast::<*mut u8>();
        if load::<u32>(option,h.option_flags) & 1 != 0 { (h.replace_home)(value,h.name_buffer,h.path_capacity); }
        else { copy_option_buffer(h.name_buffer,value,h.path_capacity); }
    }
});
export!(reovim_ExpandOldSetting, (count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    *count = 0;
    *matches = ((*(*h.windows).values).malloc)(size_of::<*mut u8>()).cast();
    let state = &*(h.completion_state)();
    if *state.index == -1 { *state.index = (h.find_option_name)(state.name,bytes(state.name).len()); }
    let value = if *state.index != -1 {
        reovim_option_value2string(option_ptr(h,*state.index),*state.flags,h);
        h.name_buffer
    } else { c"".as_ptr().cast_mut().cast() };
    **matches = reovim_escape_option_str_cmdline(value,h);
    *count = 1;
    1
});
export!(reovim_ExpandStringSetting, (context:*mut c_void, regex:*mut c_void, count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let state = &*(h.completion_state)();
    if *state.index == -1 { return 0; }
    let option = option_ptr(h,*state.index);
    let callback = load::<Option<unsafe extern "C" fn(*mut OptionExpand,*mut i32,*mut *mut *mut u8)->i32>>(option,h.option_expand_callback);
    let Some(callback) = callback else { return 0; };
    let set_argument = load::<*mut u8>(context,h.expand_line).offset(*state.start_column as isize);
    let mut args = OptionExpand{variable:option_variable(h,*state.index,*state.flags).cast(),index:*state.index,value:ptr::null_mut(),append:*state.append,include_original:!*state.append && *set_argument == 0,regex,context,set_argument};
    reovim_option_value2string(option,*state.flags,h);
    let value = reovim_escape_option_str_cmdline(h.name_buffer,h);
    args.value = value;
    let result = callback(&mut args,count,matches);
    ((*(*h.windows).values).free)(value.cast());
    result
});
export!(reovim_ExpandSettingSubtract, (context:*mut c_void, regex:*mut c_void, count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let state = &*(h.completion_state)();
    if *state.index == -1 { return reovim_ExpandOldSetting(count,matches,h); }
    let variable = option_variable(h,*state.index,*state.flags);
    let value = *variable.cast::<*mut u8>();
    let option = option_ptr(h,*state.index);
    let flags = load::<u32>(option,h.option_flags);
    if load::<i32>(option,h.option_type) == 1 { return reovim_ExpandOldSetting(count,matches,h); }
    if flags & OPTION_COMMA != 0 {
        if *value == 0 { return 0; }
        let copy = duplicate_option_text(h,bytes(value));
        let mut next = copy;
        let mut output = crate::garray::GArray{len:0,maxlen:0,itemsize:size_of::<*mut u8>() as i32,growsize:10,data:ptr::null_mut()};
        loop {
            let item = next;
            let mut comma = crate::text_unicode::entry_vim_strchr(next,b',' as i32);
            while !comma.is_null() && comma != next && *comma.sub(1) == b'\\' { comma = crate::text_unicode::entry_vim_strchr(comma.add(1),b',' as i32); }
            if !comma.is_null() { *comma = 0; next = comma.add(1); } else { next = ptr::null_mut(); }
            if *item != 0 && (h.regex_execute)(regex,item,0) != 0 {
                let item = reovim_escape_option_str_cmdline(item,h);
                crate::garray::reovim_ga_grow((*(*h.windows).values).array,&mut output,1);
                output.data.cast::<*mut u8>().add(output.len as usize).write(item);
                output.len += 1;
            }
            if next.is_null() { break; }
        }
        ((*(*h.windows).values).free)(copy.cast());
        *matches = output.data.cast();
        *count = output.len;
        return 1;
    }
    if flags & OPTION_FLAG_LIST != 0 {
        if *load::<*const u8>(context,h.expand_pattern) != 0 { return 0; }
        let length = bytes(value).len();
        if length == 0 { return 0; }
        let output = ((*(*h.windows).values).malloc)((length+1)*size_of::<*mut u8>()).cast::<*mut u8>();
        *matches = output;
        *output = duplicate_option_text(h,core::slice::from_raw_parts(value,length));
        let mut written = 1;
        if length > 1 {
            for index in 0..length { *output.add(written) = duplicate_option_text(h,core::slice::from_raw_parts(value.add(index),1)); written += 1; }
        }
        *count = written as i32;
        return 1;
    }
    reovim_ExpandOldSetting(count,matches,h)
});
export!(reovim_shortmess, (character:i32) -> bool, h, {
    let value = *h.short_message;
    !value.is_null() && (!crate::text_unicode::entry_vim_strchr(value,character).is_null()
        || (!crate::text_unicode::entry_vim_strchr(value,b'a' as i32).is_null() && !crate::text_unicode::entry_vim_strchr(h.short_message_abbreviations,character).is_null()))
});

#[repr(C)]
pub struct DependentOptionField {
    pub value: usize,
    pub saved: usize,
    pub size: usize,
    pub global: *mut c_void,
    pub saved_global: *mut c_void,
}
export!(reovim_switch_option_context, (state:*mut c_void, scope:i32, from:*mut c_void, error:*mut crate::decoration::ApiError) -> bool, h, {

    let w = &*h.windows;
    match scope {
        0 => false,
        1 => {
            if from == *w.current_win { return false; }
            let tab = crate::value::window::reovim_win_find_tabpage(from,h.windows);
            if crate::value::window::reovim_switch_win_noblock(state.cast(),from,tab,true,h.windows) == 0 {
                crate::value::window::reovim_restore_win_noblock(state.cast(),true,h.windows);
                if (*error).kind == -1 { (h.option_api_error)(error,c"Problem while switching windows".as_ptr().cast()); }
                false
            } else { true }
        }
        2 => {
            if from == *w.current_buf { return false; }
            (h.option_context_prepare)(state,from);
            true
        }
        _ => unreachable!(),
    }
});
export!(reovim_restore_option_context, (state:*mut c_void, scope:i32) -> (), h, {
    match scope {
        0 => {},
        1 => crate::value::window::reovim_restore_win_noblock(state.cast(),true,h.windows),
        2 => (h.option_context_restore)(state),
        _ => {},
    }
});
export!(reovim_get_option_value_for, (index:i32,flags:i32,scope:i32,from:*mut c_void,error:*mut crate::decoration::ApiError) -> OptionValue, h, {

    let mut storage = core::mem::MaybeUninit::<[usize;16]>::uninit();
    let state = if scope == 0 { ptr::null_mut() } else { storage.as_mut_ptr().cast() };
    let switched = reovim_switch_option_context(state,scope,from,error,h);
    if (*error).kind != -1 { return OptionValue{kind:-1,data:OptionData{number:0}}; }
    let value = reovim_get_option_value(index,flags,h);
    if switched { reovim_restore_option_context(state,scope,h); }
    value
});
export!(reovim_set_option_value_for, (name:*const u8,index:i32,value:OptionValue,flags:i32,scope:i32,from:*mut c_void,error:*mut crate::decoration::ApiError) -> (), h, {

    let mut storage = core::mem::MaybeUninit::<[usize;16]>::uninit();
    let state = if scope == 0 { ptr::null_mut() } else { storage.as_mut_ptr().cast() };
    let switched = reovim_switch_option_context(state,scope,from,error,h);
    if (*error).kind != -1 { return; }
    let message = reovim_set_option_value_handle_tty(name,index,value,flags,h);
    if !message.is_null() { (h.option_api_error)(error,message); }
    if switched { reovim_restore_option_context(state,scope,h); }
});
export!(reovim_get_tty_option, (name:*const u8) -> OptionValue, h, {
    let value = match bytes(name) {
        b"t_Co" => {
            if *h.terminal_colors <= 1 { duplicate_option_text(h,b"") }
            else { duplicate_option_text(h,(*h.terminal_colors).to_string().as_bytes()) }
        }
        b"term" => duplicate_option_text(h,if (*(h.terminal_names)(0)).is_null() { b"nvim" } else { bytes(*(h.terminal_names)(0)) }),
        b"ttytype" => duplicate_option_text(h,if (*(h.terminal_names)(1)).is_null() { b"nvim" } else { bytes(*(h.terminal_names)(1)) }),
        _ => if (h.is_tty)(name) { duplicate_option_text(h,b"") } else { ptr::null_mut() },
    };
    if value.is_null() { OptionValue{kind:-1,data:OptionData{number:0}} }
    else { OptionValue{kind:2,data:OptionData{string:OptionString{data:value,size:bytes(value).len()}}} }
});
export!(reovim_set_tty_option, (name:*const u8,value:*mut u8) -> bool, h, {
    let slot = match bytes(name) {
        b"term" => (h.terminal_names)(0),
        b"ttytype" => (h.terminal_names)(1),
        _ => return false,
    };
    if !(*slot).is_null() { ((*(*h.windows).values).free)((*slot).cast()); }
    *slot = value;
    true
});
export!(reovim_didset_options, () -> (), h, {
    (h.init_chartab)();
    reovim_didset_string_options(h);
    (h.check_spell_memory)();
    (h.check_spell_suggestion)();
    (h.compile_spell_cap)(load(*(*h.windows).current_win,(*h.windows).win_syntax));
    (h.spell_option)();
    reovim_did_set_cedit(ptr::null_mut(),h);
    reovim_did_set_breakat(ptr::null_mut(),h);
    reovim_didset_window_options(*(*h.windows).current_win,true,h);
});
export!(reovim_did_set_arabic, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    let rightleft = field::<i32>(window,h.rightleft_window);
    if load::<i32>(window,h.arabic_window) != 0 {
        if *h.terminal_bidi == 0 {
            if *rightleft == 0 { *rightleft = 1; h.changed_window_settings(window); }
            if *h.arabic_shape == 0 { *h.arabic_shape.cast_mut() = 1; (h.all_redraw)(40); }
        }
        if bytes(*h.encoding) != b"utf-8" { (h.arabic_warning)(); }
        *h.delete_combine = 1;
        let value = OptionValue{kind:2,data:OptionData{string:OptionString{data:c"arabic".as_ptr().cast_mut().cast(),size:6}}};
        reovim_set_option_value(h.keymap_index,value,2,h)
    } else {
        if *h.terminal_bidi == 0 && *rightleft != 0 {
            *rightleft = 0;
            h.changed_window_settings(window);
        }
        let buffer = load(window,(*h.windows).win_buffer);
        *field::<i64>(buffer,h.buffer_insert_mode) = 0;
        *field::<i64>(buffer,h.buffer_search_mode) = -1;
        ptr::null()
    }
});
export!(reovim_set_options_bin, (old:i32,new:i32,flags:i32) -> (), h, {
    let buffer = *(*h.windows).current_buf;
    let entries = core::slice::from_raw_parts((h.dependent_fields)(0),4);
    if new != 0 {
        if old == 0 {
            if flags & 1 == 0 {
                for entry in entries { ptr::copy_nonoverlapping(field::<u8>(buffer,entry.value),field::<u8>(buffer,entry.saved),entry.size); }
            }
            if flags & 2 == 0 {
                for entry in entries { ptr::copy_nonoverlapping(entry.global.cast::<u8>(),entry.saved_global.cast(),entry.size); }
            }
        }
        if flags & 1 == 0 {
            for entry in entries { ptr::write_bytes(field::<u8>(buffer,entry.value),0,entry.size); }
        }
        if flags & 2 == 0 {
            for entry in entries { ptr::write_bytes(entry.global.cast::<u8>(),0,entry.size); }
            *h.binary_global = 1;
        }
    } else if old != 0 {
        if flags & 1 == 0 {
            for entry in entries { ptr::copy_nonoverlapping(field::<u8>(buffer,entry.saved),field::<u8>(buffer,entry.value),entry.size); }
        }
        if flags & 2 == 0 {
            for entry in entries { ptr::copy_nonoverlapping(entry.saved_global.cast::<u8>(),entry.global.cast(),entry.size); }
        }
    }
    reovim_didset_options_sctx(flags,(h.dependent_indices)(0),h);
});
static mut PASTE_STATE: [i32; 5] = [0; 5];
export!(reovim_did_set_paste, (_args:*mut OptionSet) -> *const u8, h, {
    let globals = core::slice::from_raw_parts(h.paste_globals,5);
    let fields = core::slice::from_raw_parts((h.dependent_fields)(1),5);
    let state = core::ptr::addr_of_mut!(PASTE_STATE).cast::<i32>();
    let w = &*h.windows;
    let free = (*w.values).free;
    if **globals.last().unwrap() != 0 {
        if *state == 0 {
            let mut buffer = *w.first_buffer;
            while !buffer.is_null() {
                for entry in fields { ptr::copy_nonoverlapping(field::<u8>(buffer,entry.value),field::<u8>(buffer,entry.saved),entry.size); }
                let saved = field::<*mut u8>(buffer,h.buffer_soft_tabstop_saved);
                if !(*saved).is_null() { free((*saved).cast()); }
                let text = load::<*mut u8>(buffer,h.buffer_soft_tabstop_text);
                *saved = if !text.is_null() && text != h.empty { duplicate_option_text(h,bytes(text)) } else { ptr::null_mut() };
                buffer = load(buffer,w.buffer_next);
            }
            for (index,global) in globals[..4].iter().enumerate() { *state.add(index+1) = **global; }
            // Keep the original global save order: autoindent, expandtab, softtabstop, textwidth, wrapmargin.
            for index in [3,4,2,0,1] {
                let entry = &fields[index];
                ptr::copy_nonoverlapping(entry.global.cast::<u8>(),entry.saved_global.cast(),entry.size);
            }
            let saved = (h.paste_strings)(1);
            if !(*saved).is_null() { free((*saved).cast()); }
            let text = *(h.paste_strings)(0);
            *saved = if !text.is_null() && text != h.empty { duplicate_option_text(h,bytes(text)) } else { ptr::null_mut() };
        }
        let mut buffer = *w.first_buffer;
        while !buffer.is_null() {
            for entry in fields { ptr::write_bytes(field::<u8>(buffer,entry.value),0,entry.size); }
            let text = field::<*mut u8>(buffer,h.buffer_soft_tabstop_text);
            if !(*text).is_null() { free_option(h,*text); }
            *text = h.empty;
            let array = field::<*mut i32>(buffer,h.buffer_soft_tabstops);
            free((*array).cast());
            *array = ptr::null_mut();
            buffer = load(buffer,w.buffer_next);
        }
        *globals[0] = 0;
        *globals[1] = 0;
        if *globals[2] != 0 { (w.status_redraw_all)(); }
        *globals[2] = 0;
        *globals[3] = 0;
        for entry in fields { ptr::write_bytes(entry.global.cast::<u8>(),0,entry.size); }
        let text = (h.paste_strings)(0);
        if !(*text).is_null() { free_option(h,*text); }
        *text = h.empty;
    } else if *state != 0 {
        let mut buffer = *w.first_buffer;
        while !buffer.is_null() {
            for entry in fields { ptr::copy_nonoverlapping(field::<u8>(buffer,entry.saved),field::<u8>(buffer,entry.value),entry.size); }
            let text = field::<*mut u8>(buffer,h.buffer_soft_tabstop_text);
            if !(*text).is_null() { free_option(h,*text); }
            let saved = load::<*const u8>(buffer,h.buffer_soft_tabstop_saved);
            *text = if saved.is_null() { h.empty } else { duplicate_option_text(h,bytes(saved)) };
            let array = field::<*mut i32>(buffer,h.buffer_soft_tabstops);
            free((*array).cast());
            if !(*text).is_null() && *text != h.empty { crate::regex::reovim_tabstop_set(*text,array,h.indent); }
            else { *array = ptr::null_mut(); }
            buffer = load(buffer,w.buffer_next);
        }
        *globals[0] = *state.add(1);
        *globals[1] = *state.add(2);
        if *globals[2] != *state.add(3) { (w.status_redraw_all)(); }
        *globals[2] = *state.add(3);
        *globals[3] = *state.add(4);
        for index in [3,4,2,0,1] {
            let entry = &fields[index];
            ptr::copy_nonoverlapping(entry.saved_global.cast::<u8>(),entry.global.cast(),entry.size);
        }
        let text = (h.paste_strings)(0);
        if !(*text).is_null() { free_option(h,*text); }
        let saved = *(h.paste_strings)(1);
        *text = if saved.is_null() { h.empty } else { duplicate_option_text(h,bytes(saved)) };
    }
    *state = *globals[4];
    reovim_didset_options_sctx(3,(h.dependent_indices)(1),h);
    ptr::null()
});

export!(reovim_showoneopt, (option:*mut c_void,flags:i32) -> (), h, {
    let silent = *h.option_silent;
    *h.option_silent = false;
    *h.option_info_message = true;
    let w = &*h.windows;
    let variable = reovim_get_varp_scope_from(option,flags,*w.current_buf,*w.current_win,h);
    let boolean = load::<i32>(option,h.option_type) == 0;
    let prefix = if boolean && (if variable == field::<c_void>(*w.current_buf,h.buffer_changed) {
        !(h.buffer_is_changed)()
    } else { *variable.cast::<i32>() == 0 }) { c"no" }
        else if boolean && *variable.cast::<i32>() < 0 { c"--" } else { c"  " };
    (w.message_puts)(prefix.as_ptr().cast());
    (w.message_puts)(load(option,h.option_name));
    if !boolean {
        (h.message_character)(61);
        reovim_option_value2string(option,flags,h);
        if *h.name_buffer != 0 { (h.message_text)(h.name_buffer,bytes(h.name_buffer).len() as i32,0,false); }
    }
    *h.option_silent = silent;
    *h.option_info_message = false;
});
export!(reovim_showoptions, (all:bool,flags:i32) -> (), h, {
    let w = &*h.windows;
    let mut items = Vec::with_capacity(h.option_count);
    (h.option_list_kind)();
    (h.option_title)(if flags & 1 != 0 { 1 } else if flags & 2 != 0 { 2 } else { 0 });
    for run in 1..=2 {
        if *w.buffer_interrupt { break; }
        items.clear();
        for index in 0..h.option_count as i32 {
            let option = option_ptr(h,index);
            let name = load::<*mut u8>(option,h.option_name);
            if (w.list_message_filtered)(name) { continue; }
            let variable = if flags & 3 != 0 {
                if option_single_scope(h,index,0) { ptr::null_mut() }
                else { reovim_get_varp_scope_from(option,flags,*w.current_buf,*w.current_win,h) }
            } else { reovim_get_varp_from(option,*w.current_buf,*w.current_win,h) };
            if variable.is_null() || (!all && reovim_optval_default(index,variable,h) != 0) { continue; }
            let length = if flags & 0x20 != 0 { *w.columns }
                else if load::<i32>(option,h.option_type) == 0 { 1 }
                else {
                    reovim_option_value2string(option,flags,h);
                    let mut text = h.name_buffer;
                    let mut width = 0;
                    while *text != 0 { width += (h.pointer_cells)(text); text = text.add((h.cluster_length)(text) as usize); }
                    bytes(name).len() as i32 + width + 1
                };
            if (length <= 17 && run == 1) || (length > 17 && run == 2) { items.push(option); }
        }
        let rows = if run == 1 {
            let columns = (*w.columns/20).max(1);
            (items.len() as i32+columns-1)/columns
        } else { items.len() as i32 };
        for row in 0..rows {
            if *w.buffer_interrupt { break; }
            (h.message_character)(10);
            if *w.buffer_interrupt { break; }
            let mut column = 0;
            let mut index = row as usize;
            while index < items.len() {
                (h.message_advance)(column);
                reovim_showoneopt(items[index],flags,h);
                column += 20;
                index += rows as usize;
            }
            (w.buffer_poll)();
        }
    }
});
export!(reovim_do_one_set_option, (flags:i32,argument:*mut *mut u8,shown:*mut bool,error_buffer:*mut u8,capacity:usize,error:*mut *const u8) -> (), h, {
    let prefix = reovim_get_option_prefix(argument,h);
    let initial = *argument;
    let mut index = -1;
    let end = reovim_find_option_end(initial,&mut index,h);
    if index == -1 {
        if !(h.is_tty)(initial) { *error = h.unknown_option_error; }
        return;
    }
    let after = *end;
    let mut text = crate::text::reovim_text_skipwhite(end);
    let operation = reovim_get_op(text,h);
    if operation != 0 { text = text.add(1); }
    let next = *text;
    let option = option_ptr(h,index);
    let option_flags = load::<u32>(option,h.option_flags);
    let w = &*h.windows;
    let variable = reovim_get_varp_scope_from(option,flags,*w.current_buf,*w.current_win,h);
    if reovim_validate_opt_idx(*w.current_win,index,flags,option_flags,prefix,error,h) == 0 { return; }
    if matches!(next,b'?' | b'=' | b':' | b'!' | b'&' | b'<') {
        *argument = text;
        if next == b'&' && bytes(text).get(1..3) == Some(b"vi") {
            *argument = text.add(if *text.add(3) == b'm' { 3 } else { 2 });
        }
        if matches!(next,b'?' | b'!' | b'&' | b'<') && *(*argument).add(1) != 0
            && !matches!(*(*argument).add(1),b' ' | b'\t') { *error = h.option_trailing_error; return; }
    }
    let boolean = load::<i32>(option,h.option_type) == 0;
    if next == b'?' || (prefix == 1 && !matches!(next,b'=' | b':' | b'&' | b'<') && !boolean) {
        if *shown { (h.message_character)(10); }
        else { (h.option_list_kind)(); crate::completion::reovim_gotocmdline(true,h); *shown = true; }
        reovim_showoneopt(option,flags,h);
        if *h.option_verbose > 0 {
            if variable == load::<*mut c_void>(option,h.option_var) {
                (h.last_set_message)(load(option,h.option_context));
            } else {
                let scopes = load::<u8>(option,h.option_scopes);
                let indices = field::<isize>(option,h.option_scope_indices);
                if scopes & 2 != 0 {
                    (h.last_set_message)(field::<OptionContext>(*w.current_win,h.window_script_contexts).offset(*indices.add(1)).read());
                } else if scopes & 4 != 0 {
                    (h.last_set_message)(field::<OptionContext>(*w.current_buf,h.buffer_script_contexts).offset(*indices.add(2)).read());
                }
            }
        }
        if next != b'?' && next != 0 && !matches!(after,b' ' | b'\t') { *error = h.option_trailing_error; }
        return;
    }
    if boolean {
        if matches!(next,b'=' | b':') { *error = h.invalid_argument; return; }
        if !matches!(next,b'!' | b'&' | b'<') && next != 0 && !matches!(after,b' ' | b'\t') {
            *error = h.option_trailing_error;
            return;
        }
    } else if !matches!(next,b'=' | b':' | b'&' | b'<') { *error = h.invalid_argument; return; }
    let value = reovim_get_option_newval(index,flags,prefix,argument,next as i32,operation,option_flags,variable,error_buffer,capacity,error,h);
    if value.kind == -1 || !(*error).is_null() { return; }
    *error = reovim_set_option(index,value,flags,0,false,operation == 0,error_buffer,capacity,h);
});
unsafe fn skip_option_argument(mut text: *mut u8) -> *mut u8 {
    unsafe {
        while !matches!(*text, 0 | b' ' | b'\t') {
            if matches!(*text, b'\\' | 22) && *text.add(1) != 0 {
                text = text.add(1);
            }
            text = text.add(1);
        }
        crate::text::reovim_text_skipwhite(text)
    }
}
export!(reovim_do_set, (argument:*mut u8,flags:i32) -> i32, h, {
    let mut argument=argument;
    let mut shown = false;
    if *argument == 0 { reovim_showoptions(false,flags,h); shown = true; }
    else {
        while *argument != 0 {
            if bytes(argument).starts_with(b"all") && !(*argument.add(3)).is_ascii_alphabetic() && flags & 4 == 0 {
                argument = argument.add(3);
                if *argument == b'&' {
                    argument = argument.add(1);
                    reovim_set_options_default(flags,h);
                    reovim_didset_options(h);
                    reovim_didset_options2(h);
                    reovim_ui_refresh_options(h);
                    (h.all_redraw)(50);
                } else { reovim_showoptions(true,flags,h); shown = true; }
            } else {
                let start = argument;
                let mut error = ptr::null();
                let mut buffer = [0u8;80];
                reovim_do_one_set_option(flags,&mut argument,&mut shown,buffer.as_mut_ptr(),buffer.len(),&mut error,h);
                for _ in 0..2 {
                    argument = skip_option_argument(argument);
                    if *argument != b'=' { break; }
                }
                if !error.is_null() {
                    let offset = (h.format_option_error)(h.io_buffer,h.io_capacity,error) as isize + 2;
                    let length = argument.offset_from(start);
                    if offset+length < h.io_capacity as isize {
                        *h.io_buffer.offset(offset-2) = b':';
                        *h.io_buffer.offset(offset-1) = b' ';
                        ptr::copy(start,h.io_buffer.offset(offset),length as usize);
                        *h.io_buffer.offset(offset+length) = 0;
                    }
                    crate::value::expression::text::reovim_trans_characters((*h.windows).text_host,h.io_buffer,h.io_capacity as i32);
                    *(*h.windows).no_wait_return += 1;
                    (h.error_message)(h.io_buffer);
                    *(*h.windows).no_wait_return -= 1;
                    return 0;
                }
            }
            argument = crate::text::reovim_text_skipwhite(argument);
        }
    }
    if *h.option_silent && shown {
        *h.option_silent = false;
        *h.option_info_message = true;
        (h.message_character)(10);
        *h.option_silent = true;
        *h.option_info_message = false;
    }
    1
});
export!(reovim_ex_set, (command:*mut c_void) -> (), h, {
    let index = load::<i32>(command,h.ex_command_index);
    let mut flags = if index == h.setlocal_command { 2 } else if index == h.setglobal_command { 1 } else { 0 };
    if load::<i32>(command,h.ex_force) != 0 { flags |= 0x20; }
    reovim_do_set(load(command,(*h.windows).ex_argument),flags,h);
});

export!(reovim_did_set_cedit, (_arguments:*mut OptionSet) -> *const u8, h, {
    let value = *h.cmdline_edit_option;
    if *value == 0 { *(h.cmdline_edit_key)() = -1; }
    else {
        let key = reovim_string_to_key(value,h);
        if key == 0 || (h.cmdline_printable)(key) { return h.invalid_argument; }
        *(h.cmdline_edit_key)() = key;
    }
    ptr::null()
});

// These short accessors support migrated option callers and are not counted as new bodies.
export!(reovim_was_set_insecurely, (window:*mut c_void,index:i32,flags:i32) -> i32, h, {
    debug_assert_ne!(index,-1);
    i32::from(*reovim_insecure_flag(window,index,flags,h) & (1<<18) != 0)
});
export!(reovim_option_is_global_only, (index:i32) -> bool, h, {
    index != -1 && load::<u8>(option_ptr(h,index),h.option_scopes).is_power_of_two() && reovim_option_has_scope(index,0,h)
});
export!(reovim_option_is_window_local, (index:i32) -> bool, h, {
    index != -1 && load::<u8>(option_ptr(h,index),h.option_scopes).is_power_of_two() && reovim_option_has_scope(index,1,h)
});
export!(reovim_get_equalprg, () -> *mut u8, h, {
    let value = load::<*mut u8>(*(*h.windows).current_buf,h.buffer_equal_program);
    if *value == 0 { *h.equal_program_global } else { value }
});
export!(reovim_get_findfunc, () -> *mut u8, h, {
    let value = load::<*mut u8>(*(*h.windows).current_buf,h.buffer_find_function);
    if *value == 0 { *h.find_function_global } else { value }
});
export!(reovim_get_flp_value, (buffer:*mut c_void) -> *mut u8, h, {
    let value = load::<*mut u8>(buffer,h.buffer_formatlist);
    if value.is_null() || *value == 0 { *h.formatlist_global } else { value }
});

#[repr(C)]
pub struct OptionFoldField {
    pub index: i32,
    pub offset: usize,
}
export!(reovim_put_set, (stream:*mut c_void,command:*mut u8,index:i32,variable:*mut c_void) -> i32, h, {
    let value = reovim_optval_from_varp(index,variable,h);
    let option = option_ptr(h,index);
    let name = load::<*mut u8>(option,h.option_name);
    let flags = load::<u32>(option,h.option_flags);
    if global_local_option(h,index) && variable != load::<*mut c_void>(option,h.option_var)
        && reovim_optval_equal(value,reovim_get_option_unset_value(index,h),h) { return 1; }
    match value.kind {
        -1 => std::process::abort(),
        0 => {
            debug_assert_ne!(value.data.boolean,-1);
            let prefix = if value.data.boolean > 0 { c"" } else { c"no" };
            if (h.option_write_header)(stream,0,command,name,prefix.as_ptr().cast()) < 0 { return 0; }
        },
        1 => {
            if (h.option_write_header)(stream,1,command,name,ptr::null()) < 0 { return 0; }
            let mut character = 0;
            if reovim_wc_use_keyname(variable,&mut character,h) != 0 {
                let text = crate::keycodes::reovim_get_special_key_name(character as i32,0,h.keys);
                if (h.option_write_text)(stream,text) < 0 { return 0; }
            } else if (h.option_write_number)(stream,value.data.number) < 0 { return 0; }
        },
        2 => {
            if (h.option_write_header)(stream,1,command,name,ptr::null()) < 0 { return 0; }
            let text = value.data.string.data;
            if !text.is_null() {
                if flags & 1 != 0 {
                    let size = bytes(text).len()+1;
                    let buffer = (h.string_allocate)(size);
                    (h.replace_home)(text,buffer,size);
                    if size >= h.path_capacity && flags & OPTION_COMMA != 0 && bytes(text).contains(&b',') {
                        let part = (h.string_allocate)(size);
                        let mut valid = (h.option_write_eol)(stream) != 0;
                        let mut next = buffer;
                        while valid && *next != 0 {
                            if (h.option_write_header)(stream,2,command,name,ptr::null()) < 0 { valid = false; break; }
                            reovim_copy_option_part(&mut next,part,size,c",".as_ptr().cast_mut().cast(),h);
                            valid = (h.option_write_escaped)(stream,part,2) != 0 && (h.option_write_eol)(stream) != 0;
                        }
                        ((*(*h.windows).values).free)(buffer.cast());
                        ((*(*h.windows).values).free)(part.cast());
                        return i32::from(valid);
                    }
                    let valid = (h.option_write_escaped)(stream,buffer,2) != 0;
                    ((*(*h.windows).values).free)(buffer.cast());
                    if !valid { return 0; }
                } else if (h.option_write_escaped)(stream,text,2) == 0 { return 0; }
            }
        },
        _ => {},
    }
    i32::from((h.option_write_eol)(stream) >= 0)
});
export!(reovim_makefoldset, (stream:*mut c_void) -> i32, h, {
    for entry in core::slice::from_raw_parts(h.option_fold_fields,8) {
        if reovim_put_set(stream,c"setlocal".as_ptr().cast_mut().cast(),entry.index,field(*(*h.windows).current_win,entry.offset),h) == 0 { return 0; }
    }
    1
});
export!(reovim_makeset, (stream:*mut c_void,flags:i32,local_only:i32) -> i32, h, {
    for priority in [true,false] {
        for index in 0..h.option_count as i32 {
            let option = option_ptr(h,index);
            let option_flags = load::<u32>(option,h.option_flags);
            if option_flags & (1<<4) != 0 || priority != (option_flags & (1<<19) != 0) { continue; }
            if reovim_option_is_global_only(index,h) && flags & 1 == 0 { continue; }
            if flags & 1 != 0 && option_flags & (1<<16) != 0 { continue; }
            let w = &*h.windows;
            let mut variable = reovim_get_varp_scope_from(option,flags,*w.current_buf,*w.current_win,h);
            if variable.is_null() || (flags & 1 != 0 && reovim_optval_default(index,variable,h) != 0) { continue; }
            let option_variable = load::<*const c_void>(option,h.option_var);
            if flags & 0x80 != 0 && (option_variable == *h.option_completion_variables.add(7) || option_variable == *h.option_completion_variables.add(6)) { continue; }
            let mut round = 2;
            let mut local = ptr::null_mut();
            if reovim_option_is_window_local(index,h) {
                if flags & 2 == 0 { continue; }
                if flags & 1 == 0 && local_only == 0 {
                    let fresh = reovim_get_varp_scope_from(option,1,*w.current_buf,*w.current_win,h);
                    if reovim_optval_default(index,fresh,h) == 0 { round = 1; local = variable; variable = fresh; }
                }
            }
            while round <= 2 {
                let command = if round == 1 || flags & 1 != 0 { c"set" } else { c"setlocal" };
                let guarded = index == *h.option_guard_indices || index == *h.option_guard_indices.add(1);
                if guarded && ((h.option_write_header)(stream,3,ptr::null(),load(option,h.option_name),*variable.cast::<*mut u8>()) < 0 || (h.option_write_eol)(stream)<0) { return 0; }
                if reovim_put_set(stream,command.as_ptr().cast_mut().cast(),index,variable,h) == 0 { return 0; }
                if guarded && (h.option_write_line)(stream,c"endif".as_ptr().cast_mut().cast()) == 0 { return 0; }
                variable = local; round += 1;
            }
        }
    }
    1
});

#[repr(C)]
pub struct BufferOptionOperation {
    pub kind: i32,
    pub index: i32,
    pub offset: usize,
    pub size: usize,
    pub source: *const c_void,
    pub constant: i64,
}
unsafe fn buffer_option_context(h: &OptionHost, buffer: *mut c_void, offset: usize, index: i32) {
    unsafe {
        *field::<OptionContext>(buffer, offset) = load(option_ptr(h, index), h.option_context);
    }
}
unsafe fn apply_buffer_option_operations(h: &OptionHost, buffer: *mut c_void) {
    unsafe {
        let mut count = 0;
        let operations = (h.buffer_copy_operations)(&mut count);
        for operation in core::slice::from_raw_parts(operations, count) {
            let destination = field::<u8>(buffer, operation.offset);
            match operation.kind {
                0 => ptr::copy_nonoverlapping(
                    operation.source.cast::<u8>(),
                    destination,
                    operation.size,
                ),
                1 => {
                    *destination.cast::<*mut u8>() =
                        duplicate_option_text(h, bytes(*operation.source.cast::<*mut u8>()))
                }
                2 => buffer_option_context(h, buffer, operation.offset, operation.index),
                3 => *destination.cast::<*mut u8>() = h.empty,
                4 => match operation.size {
                    1 => *destination = operation.constant as u8,
                    2 => *destination.cast::<i16>() = operation.constant as i16,
                    4 => *destination.cast::<i32>() = operation.constant as i32,
                    8 => *destination.cast::<i64>() = operation.constant,
                    _ => unreachable!(),
                },
                5 => (h.buffer_copy_callback)(operation.constant as i32, buffer),
                6 => {
                    if *h.buffer_swap_flags & h.buffer_no_swap != 0 {
                        ptr::write_bytes(destination, 0, operation.size);
                    } else {
                        ptr::copy_nonoverlapping(
                            operation.source.cast::<u8>(),
                            destination,
                            operation.size,
                        );
                        buffer_option_context(h, buffer, h.buffer_swap_context, operation.index);
                    }
                }
                7 => {
                    let value = *operation.source.cast::<*mut u8>();
                    if !value.is_null() && value != h.empty {
                        crate::regex::reovim_tabstop_set(value, destination.cast(), h.indent);
                    } else {
                        *destination.cast::<*mut i32>() = ptr::null_mut();
                    }
                }
                8 => {
                    let value = *operation.source.cast::<*mut u8>();
                    *destination.cast::<*mut u8>() = if value.is_null() {
                        ptr::null_mut()
                    } else {
                        duplicate_option_text(h, bytes(value))
                    };
                }
                9 => *destination.cast::<i16>() |= operation.constant as i16,
                _ => unreachable!(),
            }
        }
    }
}
unsafe fn copy_buffer_tabstops(h: &OptionHost, buffer: *mut c_void) {
    unsafe {
        let value = *h.variable_tabstops_global;
        let array = field::<*mut i32>(buffer, h.buffer_tabstops);
        if !value.is_null() && *value != 0 && (*array).is_null() {
            crate::regex::reovim_tabstop_set(value, array, h.indent);
        } else {
            *array = ptr::null_mut();
        }
    }
}
export!(reovim_buf_copy_options, (buffer:*mut c_void,flags:i32) -> (), h, {
    let w = &*h.windows;
    let cpoptions = *w.buffer_cpoptions;
    let mut should_copy = true;
    let mut did_keyword = false;
    if !cpoptions.is_null() {
        let initialized = load::<bool>(buffer,w.buffer_options_initialized);
        let cpo = bytes(cpoptions);
        if (!cpo.contains(&b'S') || flags & 1 == 0) && (initialized || (flags & 1 == 0 && cpo.contains(&b's'))) { should_copy = false; }
        if should_copy || flags & 2 != 0 {
            ptr::write_bytes(field::<u8>(buffer,h.buffer_script_contexts),0,h.buffer_context_bytes);
            let preserve_help = (flags & 4 != 0 && load::<bool>(buffer,h.buffer_help)) || initialized;
            let saved_keywords = if preserve_help {
                let slot = field::<*mut u8>(buffer,h.buffer_keyword_option);
                let value = *slot; *slot = ptr::null_mut(); value
            } else { ptr::null_mut() };
            crate::value::window::reovim_free_buf_options(buffer,!initialized,h.windows);
            if !initialized {
                *field::<i32>(buffer,h.buffer_readonly) = 0;
                *field::<*mut u8>(buffer,h.buffer_encoding) = duplicate_option_text(h,bytes(*h.file_encoding));
                let format = match **h.fileformats {
                    b'm' => c"mac".as_ptr().cast(),b'd' => c"dos".as_ptr().cast(),b'u' => c"unix".as_ptr().cast(),_ => *h.fileformat_global,
                };
                *field::<*mut u8>(buffer,h.buffer_format) = duplicate_option_text(h,bytes(format));
                *field::<*mut u8>(buffer,h.buffer_hidden) = h.empty;
                *field::<*mut u8>(buffer,h.buffer_type) = h.empty;
            }
            apply_buffer_option_operations(h,buffer);
            if preserve_help {
                *field::<*mut u8>(buffer,h.buffer_keyword_option) = saved_keywords;
                copy_buffer_tabstops(h,buffer);
            } else {
                *field::<*mut u8>(buffer,h.buffer_keyword_option) = duplicate_option_text(h,bytes(*h.keyword_global));
                buffer_option_context(h,buffer,*h.buffer_help_contexts,*h.buffer_help_indices);
                did_keyword = true;
                *field::<i64>(buffer,h.buffer_tabstop_value) = *h.buffer_tabstop_global;
                buffer_option_context(h,buffer,*h.buffer_help_contexts.add(1),*h.buffer_help_indices.add(1));
                *field::<*mut u8>(buffer,h.buffer_tabstop_text) = duplicate_option_text(h,bytes(*h.variable_tabstops_global));
                buffer_option_context(h,buffer,*h.buffer_help_contexts.add(2),*h.buffer_help_indices.add(2));
                copy_buffer_tabstops(h,buffer);
                *field::<bool>(buffer,h.buffer_help) = false;
                if *load::<*mut u8>(buffer,h.buffer_type) == b'h' { reovim_clear_string_option(field(buffer,h.buffer_type),h); }
                *field::<i32>(buffer,h.buffer_modifiable) = *h.modifiable_global;
                buffer_option_context(h,buffer,*h.buffer_help_contexts.add(3),*h.buffer_help_indices.add(3));
            }
        }
        if should_copy { *field::<bool>(buffer,w.buffer_options_initialized) = true; }
    }
    reovim_check_buf_options(buffer,h);
    if did_keyword { (h.buffer_chartab)(buffer,false); }
});

/// # Safety
/// Output provides capacity usize slots; returns the required native ABI count.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_options_layout(out: *mut usize, capacity: usize) -> usize {
    let layout = [
        core::mem::size_of::<OptionHost>(),
        core::mem::align_of::<OptionHost>(),
        core::mem::offset_of!(OptionHost, windows),
        core::mem::size_of::<*const crate::value::window::WindowHost>(),
        core::mem::offset_of!(OptionHost, secure),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, empty),
        core::mem::size_of::<*mut u8>(),
        core::mem::offset_of!(OptionHost, invalid_argument),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, unclosed_expression),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, unbalanced_groups),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, status_keys),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, status_error),
        core::mem::size_of::<*mut u8>(),
        core::mem::offset_of!(OptionHost, status_error_capacity),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, sign_values),
        core::mem::size_of::<*const *const u8>(),
        core::mem::offset_of!(OptionHost, window_sign_option),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_min_sign_width),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_max_sign_width),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_sign_width),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, view_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, session_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, fileformats_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, fileformat_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, option_var),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option_flags),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option_flags_var),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option_values),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option_values_len),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *mut c_void>(),
        core::mem::offset_of!(OptionHost, format_illegal),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, i32)>(),
        core::mem::offset_of!(OptionHost, format_after),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, i32)>(),
        core::mem::offset_of!(OptionHost, format_field),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, *const u8, *const u8)>(),
        core::mem::offset_of!(OptionHost, string_option_indices),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, string_option_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, backspace),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, backup_extension),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, patch_extension),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, breakat),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, help_language),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, keymodel),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, verbose_file),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, complete_options),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, breakat_flags),
        core::mem::size_of::<*mut u8>(),
        core::mem::offset_of!(OptionHost, keymodel_stop),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, keymodel_start),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, visual_active),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, preview_active),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, highlight_initial),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, backup_equal_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, unsupported_option),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, showbreak_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, percent_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, comma_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, complete_values),
        core::mem::size_of::<*const *const u8>(),
        core::mem::offset_of!(OptionHost, complete_flags),
        core::mem::size_of::<*mut u32>(),
        core::mem::offset_of!(OptionHost, ambiwidth_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, window_briopt),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_briopt_list),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_nrwidth_lines),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_complete),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_complete_flags),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, briopt),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, *mut c_void) -> bool>(),
        core::mem::offset_of!(OptionHost, all_redraw),
        core::mem::size_of::<unsafe extern "C" fn(i32)>(),
        core::mem::offset_of!(OptionHost, buffer_redraw),
        core::mem::size_of::<unsafe extern "C" fn(i32)>(),
        core::mem::offset_of!(OptionHost, init_chartab),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, validate_message_grid),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, fill_cursorline_flags),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, *mut c_void) -> i32>(),
        core::mem::offset_of!(OptionHost, diffanchors),
        core::mem::size_of::<unsafe extern "C" fn(bool) -> i32>(),
        core::mem::offset_of!(OptionHost, check_events),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8) -> i32>(),
        core::mem::offset_of!(OptionHost, valid_filetype),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> bool>(),
        core::mem::offset_of!(OptionHost, fold_expression),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void) -> bool>(),
        core::mem::offset_of!(OptionHost, fold_indent),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void) -> bool>(),
        core::mem::offset_of!(OptionHost, fold_marker),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void) -> bool>(),
        core::mem::offset_of!(OptionHost, fold_diff),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void) -> bool>(),
        core::mem::offset_of!(OptionHost, fold_update),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, new_fold_level),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, check_keyword),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8) -> i32>(),
        core::mem::offset_of!(OptionHost, buffer_chartab),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, bool) -> i32>(),
        core::mem::offset_of!(OptionHost, scriptlocal_name),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, messages_changed),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, check_spell_memory),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, check_spell_suggestion),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, check_wildmode),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, verbose_stop),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, verbose_open),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, compute_columns),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, pointer_cells),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> i32>(),
        core::mem::offset_of!(OptionHost, cluster_length),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> i32>(),
        core::mem::offset_of!(OptionHost, character),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> i32>(),
        core::mem::offset_of!(OptionHost, keyword_global),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, fileformats),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, showbreak),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, backupcopy),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, tagcase),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, virtualedit),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, itemalign),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, sessionoptions),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, backup_flags),
        core::mem::size_of::<*mut u32>(),
        core::mem::offset_of!(OptionHost, tag_flags),
        core::mem::size_of::<*mut u32>(),
        core::mem::offset_of!(OptionHost, virtual_flags),
        core::mem::size_of::<*mut u32>(),
        core::mem::offset_of!(OptionHost, itemalign_flags),
        core::mem::size_of::<*mut u32>(),
        core::mem::offset_of!(OptionHost, session_flags),
        core::mem::size_of::<*mut u32>(),
        core::mem::offset_of!(OptionHost, spell_flags),
        core::mem::size_of::<*mut u32>(),
        core::mem::offset_of!(OptionHost, backup_values),
        core::mem::size_of::<*const *const u8>(),
        core::mem::offset_of!(OptionHost, tag_values),
        core::mem::size_of::<*const *const u8>(),
        core::mem::offset_of!(OptionHost, virtual_values),
        core::mem::size_of::<*const *const u8>(),
        core::mem::offset_of!(OptionHost, session_values),
        core::mem::size_of::<*const *const u8>(),
        core::mem::offset_of!(OptionHost, spell_values),
        core::mem::size_of::<*const *const u8>(),
        core::mem::offset_of!(OptionHost, magic_override),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, magic),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, state),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, window_cursorline_option),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_cursorline_flags),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_showbreak),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_format),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_binary),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_terminal),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, command_force_format),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, command_force_binary),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_scrolloff),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_backupcopy),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_backup_flags),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_tagcase),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_tag_flags),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_soft_tabstops),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_tabstops),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_virtualedit),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_virtual_flags),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_virtual_column),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, syntax_spell_flags),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, global_scrolloff),
        core::mem::size_of::<*const i64>(),
        core::mem::offset_of!(OptionHost, tabline_redraw),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, need_title),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, title_syntax),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, indent),
        core::mem::size_of::<*const crate::regex::IndentHost>(),
        core::mem::offset_of!(OptionHost, prompt_buffer),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void) -> bool>(),
        core::mem::offset_of!(OptionHost, set_fileformat_string),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, i32)>(),
        core::mem::offset_of!(OptionHost, redraw_buffer_status),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, title_changed),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, hex_pair),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> i32>(),
        core::mem::offset_of!(OptionHost, char_cells),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> i32>(),
        core::mem::offset_of!(OptionHost, glyph_from_char),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> u32>(),
        core::mem::offset_of!(OptionHost, glyph_from_text),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, *mut i32) -> u32>(),
        core::mem::offset_of!(OptionHost, option_type),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option_scopes),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_changed),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_is_changed),
        core::mem::size_of::<unsafe extern "C" fn() -> bool>(),
        core::mem::offset_of!(OptionHost, format_number),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, i64)>(),
        core::mem::offset_of!(OptionHost, format_quoted),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, *const u8)>(),
        core::mem::offset_of!(OptionHost, equalalways),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, highlight_search),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, desired_height),
        core::mem::size_of::<*const i64>(),
        core::mem::offset_of!(OptionHost, desired_width),
        core::mem::size_of::<*const i64>(),
        core::mem::offset_of!(OptionHost, help_height),
        core::mem::size_of::<*const i64>(),
        core::mem::offset_of!(OptionHost, title_length),
        core::mem::size_of::<*const i64>(),
        core::mem::offset_of!(OptionHost, window_lines),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, update_count),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, undo_levels),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, screen_rows),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, startup),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, readonly_mode),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, preview_window_error),
        core::mem::size_of::<unsafe extern "C" fn() -> *const u8>(),
        core::mem::offset_of!(OptionHost, key_enter),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, buffer_listed),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_modified_was_set),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_readonly),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_warned),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_shiftwidth),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_swapfile),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_undolevels),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_help),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_preview),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_scrollbind),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_scrollbind_pos),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_smoothscroll),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_blend),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, binary_options),
        core::mem::size_of::<unsafe extern "C" fn(i32, i32, i32)>(),
        core::mem::offset_of!(OptionHost, buflisted_event),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, bool)>(),
        core::mem::offset_of!(OptionHost, diff_adjust),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, fold_syntax),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void) -> bool>(),
        core::mem::offset_of!(OptionHost, show_mode),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, status_redraw),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, save_file_format),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, invalidate_blends),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, popup_drawn),
        core::mem::size_of::<unsafe extern "C" fn() -> bool>(),
        core::mem::offset_of!(OptionHost, popup_redraw),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, scrollback_changed),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, check_scrollbind),
        core::mem::size_of::<unsafe extern "C" fn(bool)>(),
        core::mem::offset_of!(OptionHost, get_topline),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void) -> i32>(),
        core::mem::offset_of!(OptionHost, parse_cino),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, spell_language),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void) -> *const u8>(),
        core::mem::offset_of!(OptionHost, open_swap),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, close_swap),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, bool)>(),
        core::mem::offset_of!(OptionHost, open_swapfiles),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, undo_sync),
        core::mem::size_of::<unsafe extern "C" fn(bool)>(),
        core::mem::offset_of!(OptionHost, check_blending),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, mouse_scroll),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, shada),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, listchars),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, fillchars),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, mouse_vertical),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, mouse_horizontal),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, window_listchars),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_fillchars),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_modifiable),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, listchars_conflict),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, fillchars_conflict),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, modifiable_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, didset_vim),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, didset_runtime),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, completion_callbacks),
        core::mem::size_of::<unsafe extern "C" fn(*mut OptionSet) -> i32>(),
        core::mem::offset_of!(OptionHost, shada_parameter),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> i32>(),
        core::mem::offset_of!(OptionHost, format_missing),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, i32)>(),
        core::mem::offset_of!(OptionHost, set_characters),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut c_void, *const u8, i32, bool, *mut u8, usize) -> *const u8,
        >(),
        core::mem::offset_of!(OptionHost, valid_spellfile),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> bool>(),
        core::mem::offset_of!(OptionHost, valid_spelllang),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> bool>(),
        core::mem::offset_of!(OptionHost, spell_option),
        core::mem::size_of::<unsafe extern "C" fn() -> *const u8>(),
        core::mem::offset_of!(OptionHost, unset_environment),
        core::mem::size_of::<unsafe extern "C" fn(*const u8)>(),
        core::mem::offset_of!(OptionHost, redraw_titles),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, memline_flags),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, redraw_buffer),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, i32)>(),
        core::mem::offset_of!(OptionHost, redraw_window_line),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, i32)>(),
        core::mem::offset_of!(OptionHost, list_char_table),
        core::mem::size_of::<*const CharEntry>(),
        core::mem::offset_of!(OptionHost, list_char_table_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, fill_char_table),
        core::mem::size_of::<*const CharEntry>(),
        core::mem::offset_of!(OptionHost, fill_char_table_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, list_char_state),
        core::mem::size_of::<*mut ListChars>(),
        core::mem::offset_of!(OptionHost, fill_char_state),
        core::mem::size_of::<*mut FillChars>(),
        core::mem::offset_of!(OptionHost, window_list_char_state),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_fill_char_state),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, char_count_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, char_width_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, leadtab_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, glyph_from_string),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> u32>(),
        core::mem::offset_of!(OptionHost, buffer_strings_before_cino),
        core::mem::size_of::<*const usize>(),
        core::mem::offset_of!(OptionHost, buffer_strings_before_cino_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_strings_after_cino),
        core::mem::size_of::<*const usize>(),
        core::mem::offset_of!(OptionHost, buffer_strings_after_cino_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, tags_global),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, path_global),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, spell_suggest_global),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, option_immutable),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option_default),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, name_buffer),
        core::mem::size_of::<*mut u8>(),
        core::mem::offset_of!(OptionHost, path_capacity),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expand_environment),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, *mut u8, usize, bool, bool, *const u8)>(
        ),
        core::mem::offset_of!(OptionHost, keyword_program),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, find_option_name),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, usize) -> i32>(),
        core::mem::offset_of!(OptionHost, modeline_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, user_id),
        core::mem::size_of::<unsafe extern "C" fn() -> u32>(),
        core::mem::offset_of!(OptionHost, autocomplete_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, autoread_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, fsync_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, scrolloff_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, sidescrolloff_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, undolevels_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, scoped_variable),
        core::mem::size_of::<unsafe extern "C" fn(i32, i32) -> *mut c_void>(),
        core::mem::offset_of!(OptionHost, background),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, file_encoding),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, encoding),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, insert_mode_global),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, search_mode_global),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, buffer_keymap),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_insert_mode),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_search_mode),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_type),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_prompt_mark),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_highlight),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_type_values),
        core::mem::size_of::<*const *const u8>(),
        core::mem::offset_of!(OptionHost, mark_line),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, mark_column),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, mark_column_add),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, mark_number),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, mark_timestamp),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, mark_view_top),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, mark_view_skip),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, mark_additional),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, max_line),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, comments_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, no_script_id),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, scoped_variable_from),
        core::mem::size_of::<unsafe extern "C" fn(i32, i32, *mut c_void, *mut c_void) -> *mut c_void>(
        ),
        core::mem::offset_of!(OptionHost, canon_encoding),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, reload_spell),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, init_keymap),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut u8>(),
        core::mem::offset_of!(OptionHost, status_redraw_buffer),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, init_highlight),
        core::mem::size_of::<unsafe extern "C" fn(bool, bool)>(),
        core::mem::offset_of!(OptionHost, variable_value),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, unlet),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, usize, bool) -> i32>(),
        core::mem::offset_of!(OptionHost, terminal_theme),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, bool)>(),
        core::mem::offset_of!(OptionHost, parse_window_highlight),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, *mut c_void) -> bool>(),
        core::mem::offset_of!(OptionHost, option_direct),
        core::mem::size_of::<unsafe extern "C" fn(i32, OptionValue, i32, i32)>(),
        core::mem::offset_of!(OptionHost, free_filemark),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, completion_original),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, completion_getter),
        core::mem::size_of::<*mut Option<OptionGetter>>(),
        core::mem::offset_of!(OptionHost, expand_pattern),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expand_eiw),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, io_buffer),
        core::mem::size_of::<*mut u8>(),
        core::mem::offset_of!(OptionHost, io_capacity),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, diff_algorithm_values),
        core::mem::size_of::<*const *const u8>(),
        core::mem::offset_of!(OptionHost, diff_algorithm_values_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, diff_inline_values),
        core::mem::size_of::<*const *const u8>(),
        core::mem::offset_of!(OptionHost, diff_inline_values_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, ruler_format),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, window_border),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, popup_border),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, ruler_width),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, statusline_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, window_config_size),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, regex_execute),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *const u8, i32) -> i32>(),
        core::mem::offset_of!(OptionHost, expand_generic),
        core::mem::size_of::<
            unsafe extern "C" fn(
                *const u8,
                *mut c_void,
                *mut c_void,
                *mut *mut *mut u8,
                *mut i32,
                OptionGetter,
                bool,
            ),
        >(),
        core::mem::offset_of!(OptionHost, completion_callback),
        core::mem::size_of::<OptionGetter>(),
        core::mem::offset_of!(OptionHost, listchars_name),
        core::mem::size_of::<OptionGetter>(),
        core::mem::offset_of!(OptionHost, fillchars_name),
        core::mem::size_of::<OptionGetter>(),
        core::mem::offset_of!(OptionHost, expand_string_generic),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut OptionExpand, *mut i32, *mut *mut *mut u8) -> i32,
        >(),
        core::mem::offset_of!(OptionHost, event_name),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, i32, bool) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, format_event_name),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, bool, *const u8)>(),
        core::mem::offset_of!(OptionHost, configure_float),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, digits_int),
        core::mem::size_of::<unsafe extern "C" fn(*mut *mut u8, bool, i32) -> i32>(),
        core::mem::offset_of!(OptionHost, init_window_config),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, border_parser),
        core::mem::size_of::<*const crate::api::win_config::Host>(),
        core::mem::offset_of!(OptionHost, clear_error),
        core::mem::size_of::<unsafe extern "C" fn(*mut crate::decoration::ApiError)>(),
        core::mem::offset_of!(OptionHost, option_size),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, local_option_fields),
        core::mem::size_of::<*const LocalOptionField>(),
        core::mem::offset_of!(OptionHost, forced_local_option_fields),
        core::mem::size_of::<*const LocalOptionField>(),
        core::mem::offset_of!(OptionHost, window_options_size),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, variable_error),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, buffer_wrapmargin),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, modeline_expression),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, sandbox),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, modeline_error),
        core::mem::size_of::<unsafe extern "C" fn() -> *const u8>(),
        core::mem::offset_of!(OptionHost, modeline_expression_error),
        core::mem::size_of::<unsafe extern "C" fn() -> *const u8>(),
        core::mem::offset_of!(OptionHost, sandbox_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, foldmethod_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, wrap_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, window_diff),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_grid_blending),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, highlight_changed),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, insecure_local_fields),
        core::mem::size_of::<*const LocalOptionField>(),
        core::mem::offset_of!(OptionHost, insecure_global_fields),
        core::mem::size_of::<*const LocalOptionField>(),
        core::mem::offset_of!(OptionHost, buffer_soft_tabstop_text),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_tabstop_text),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_highlight_namespace),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_winhl_namespace),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_highlight_dirty),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, providers),
        core::mem::size_of::<*const crate::decoration::ProviderHost>(),
        core::mem::offset_of!(OptionHost, highlight_groups),
        core::mem::size_of::<*const crate::highlight_group::GroupHost>(),
        core::mem::offset_of!(OptionHost, create_namespace),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, define_highlight),
        core::mem::size_of::<unsafe extern "C" fn(i32, i32, crate::highlight::HlAttrs, i32)>(),
        core::mem::offset_of!(OptionHost, number_rules),
        core::mem::size_of::<*const NumberRule>(),
        core::mem::offset_of!(OptionHost, min_height),
        core::mem::size_of::<*const i64>(),
        core::mem::offset_of!(OptionHost, min_width),
        core::mem::size_of::<*const i64>(),
        core::mem::offset_of!(OptionHost, positive_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, height_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, width_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, scroll_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, quickfix_min_error),
        core::mem::size_of::<unsafe extern "C" fn() -> *const u8>(),
        core::mem::offset_of!(OptionHost, quickfix_max_error),
        core::mem::size_of::<unsafe extern "C" fn() -> *const u8>(),
        core::mem::offset_of!(OptionHost, lines_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, columns_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, pumblend_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, scrolljump_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, scroll_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, min_columns),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, format_minimum),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, bool, i32)>(),
        core::mem::offset_of!(OptionHost, keys),
        core::mem::size_of::<*const crate::keycodes::KeyHost>(),
        core::mem::offset_of!(OptionHost, zero_key),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, wild_character),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, wild_character_mapping),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, number_required_error),
        core::mem::size_of::<unsafe extern "C" fn() -> *const u8>(),
        core::mem::offset_of!(OptionHost, option_set_value),
        core::mem::size_of::<unsafe extern "C" fn(i32, OptionValue, i32) -> *const u8>(),
        core::mem::offset_of!(OptionHost, option_name),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option_set_callback),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option_context),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option_scope_indices),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_syntax_option),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_filetype),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_formatlist),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_flags),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_script_contexts),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_script_contexts),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_all_script_contexts),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_winbar),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, mouse_option),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, formatlist_global),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, winbar_global),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, secure_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, unknown_option_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, current_context),
        core::mem::size_of::<*const OptionContext>(),
        core::mem::offset_of!(OptionHost, syntax_recursion),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, syn_set_flag),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, max_column),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, syntax_event),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, optionset_event),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, option_type_var),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, option_old_var),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, option_new_var),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, option_command_var),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, option_old_local_var),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, option_old_global_var),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, set_value_error),
        core::mem::size_of::<*mut u8>(),
        core::mem::offset_of!(OptionHost, set_direct_error),
        core::mem::size_of::<*mut u8>(),
        core::mem::offset_of!(OptionHost, set_tty_error),
        core::mem::size_of::<*mut u8>(),
        core::mem::offset_of!(OptionHost, translate),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> *const u8>(),
        core::mem::offset_of!(OptionHost, format_type_error),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, *const u8, i32, i32, *const u8)>(
        ),
        core::mem::offset_of!(OptionHost, sourcing_line),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, lua_set_context),
        core::mem::size_of::<unsafe extern "C" fn(*mut OptionContext)>(),
        core::mem::offset_of!(OptionHost, autocommands),
        core::mem::size_of::<unsafe extern "C" fn(i32, *mut u8, *mut u8, bool, *mut c_void) -> bool>(
        ),
        core::mem::offset_of!(OptionHost, filetype_autocommands),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, bool) -> bool>(),
        core::mem::offset_of!(OptionHost, source_runtime),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8)>(),
        core::mem::offset_of!(OptionHost, option_as_tv),
        core::mem::size_of::<unsafe extern "C" fn(OptionValue, bool) -> crate::value::Value>(),
        core::mem::offset_of!(OptionHost, get_vim_string),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, set_vim_value),
        core::mem::size_of::<unsafe extern "C" fn(i32, *mut crate::value::Value)>(),
        core::mem::offset_of!(OptionHost, set_vim_string),
        core::mem::size_of::<unsafe extern "C" fn(i32, *const u8, isize)>(),
        core::mem::offset_of!(OptionHost, reset_option_vars),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, ui_option_set),
        core::mem::size_of::<unsafe extern "C" fn(OptionString, crate::decoration::ApiObject)>(),
        core::mem::offset_of!(OptionHost, is_tty),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> bool>(),
        core::mem::offset_of!(OptionHost, format_unknown_option),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, *const u8)>(),
        core::mem::offset_of!(OptionHost, error_message),
        core::mem::size_of::<unsafe extern "C" fn(*const u8)>(),
        core::mem::offset_of!(OptionHost, window_copy_fields),
        core::mem::size_of::<*const OptionCopyField>(),
        core::mem::offset_of!(OptionHost, window_copy_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_string_fields),
        core::mem::size_of::<*const usize>(),
        core::mem::offset_of!(OptionHost, window_string_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_option_diff_saved),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, quickfix_history),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, environment_value),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, full_filename),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, bool) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, set_environment),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, *const u8, i32) -> i32>(),
        core::mem::offset_of!(OptionHost, resize_quickfix),
        core::mem::size_of::<unsafe extern "C" fn(i32)>(),
        core::mem::offset_of!(OptionHost, resize_location),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, i32)>(),
        core::mem::offset_of!(OptionHost, eval_expression),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8) -> *mut crate::value::Value>(),
        core::mem::offset_of!(OptionHost, callback_free),
        core::mem::size_of::<unsafe extern "C" fn(*mut crate::value::Callback)>(),
        core::mem::offset_of!(OptionHost, callback_from_value),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut crate::value::Callback, *const crate::value::Value) -> bool,
        >(),
        core::mem::offset_of!(OptionHost, screen_lines),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, screen_columns),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, scroll_jump),
        core::mem::size_of::<*mut i64>(),
        core::mem::offset_of!(OptionHost, undo_file),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, buffer_undo_file),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, window_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, status_height),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, updating_screen),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, screen_resize),
        core::mem::size_of::<unsafe extern "C" fn(i32, i32)>(),
        core::mem::offset_of!(OptionHost, check_screen_size),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, undo_hash),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut u8)>(),
        core::mem::offset_of!(OptionHost, read_undo),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, *const u8, *const u8)>(),
        core::mem::offset_of!(OptionHost, option_shortname),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, arena_dict),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, usize) -> crate::decoration::ApiDict>(
        ),
        core::mem::offset_of!(OptionHost, invalid_option_name),
        core::mem::size_of::<unsafe extern "C" fn(*mut crate::decoration::ApiError, *const u8)>(),
        core::mem::offset_of!(OptionHost, completion_state),
        core::mem::size_of::<unsafe extern "C" fn() -> *const OptionCompletionState>(),
        core::mem::offset_of!(OptionHost, option_expand_callback),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expand_line),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, escape_characters),
        core::mem::size_of::<*const *mut u8>(),
        core::mem::offset_of!(OptionHost, arabic_shape),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, terminal_bidi),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, short_message),
        core::mem::size_of::<*const *mut u8>(),
        core::mem::offset_of!(OptionHost, short_message_abbreviations),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, escape_remove),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> bool>(),
        core::mem::offset_of!(OptionHost, grapheme_break),
        core::mem::size_of::<crate::grapheme::Break>(),
        core::mem::offset_of!(OptionHost, string_allocate),
        core::mem::size_of::<crate::text::Alloc>(),
        core::mem::offset_of!(OptionHost, trans_character),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, replace_home),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, *mut u8, usize)>(),
        core::mem::offset_of!(OptionHost, expand_context),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expand_shell),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, wildoption_flags),
        core::mem::size_of::<*const u32>(),
        core::mem::offset_of!(OptionHost, wildoption_fuzzy),
        core::mem::size_of::<u32>(),
        core::mem::offset_of!(OptionHost, fuzzy_blocked_contexts),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, fuzzy_blocked_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, completion_contexts),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, completion_commands),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, completion_selectors),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *mut i32>(),
        core::mem::offset_of!(OptionHost, menu_separator),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> bool>(),
        core::mem::offset_of!(OptionHost, shell_csh),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, filename_tail),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, regex),
        core::mem::size_of::<*const crate::regex::RegexHost>(),
        core::mem::offset_of!(OptionHost, expand_backslash),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expand_files),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expand_file_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expand_original),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, free_wild),
        core::mem::size_of::<unsafe extern "C" fn(i32, *mut *mut u8)>(),
        core::mem::offset_of!(OptionHost, file_ignore_case),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, wildmode_beep),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, mbyte),
        core::mem::size_of::<*const crate::value::mbyte::MbyteHost>(),
        core::mem::offset_of!(OptionHost, option_context_prepare),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut c_void)>(),
        core::mem::offset_of!(OptionHost, option_context_restore),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, option_api_error),
        core::mem::size_of::<unsafe extern "C" fn(*mut crate::decoration::ApiError, *const u8)>(),
        core::mem::offset_of!(OptionHost, terminal_colors),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, compile_spell_cap),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void) -> *const u8>(),
        core::mem::offset_of!(OptionHost, arabic_window),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, rightleft_window),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, delete_combine),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, keymap_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, arabic_warning),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, dependent_fields),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *const DependentOptionField>(),
        core::mem::offset_of!(OptionHost, dependent_indices),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *mut i32>(),
        core::mem::offset_of!(OptionHost, binary_global),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, paste_globals),
        core::mem::size_of::<*const *mut i32>(),
        core::mem::offset_of!(OptionHost, paste_strings),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *mut *mut u8>(),
        core::mem::offset_of!(OptionHost, buffer_soft_tabstop_saved),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, cmdline),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut c_void>(),
        core::mem::offset_of!(OptionHost, cmdline_new_position),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut i32>(),
        core::mem::offset_of!(OptionHost, cmdline_offsets),
        core::mem::size_of::<*const usize>(),
        core::mem::offset_of!(OptionHost, cmdline_color_vector),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, command_mode),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, cmdline_stars),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, cmdline_silent),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, cmdline_window_type),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, cmdline_window_level),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, text_lock),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, all_buffer_lock),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, buffer_read_lock),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expression_map_locked),
        core::mem::size_of::<unsafe extern "C" fn() -> bool>(),
        core::mem::offset_of!(OptionHost, locked_buffer_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, locked_all_buffer_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, key_typed),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, exmode_active),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, message_lines_left),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, message_no_more),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, skip_redraw),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, cmdline_redrawing),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, cmdline_was_drawn),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, message_goto),
        core::mem::size_of::<unsafe extern "C" fn(i32, i32)>(),
        core::mem::offset_of!(OptionHost, message_clear),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, message_restart_cmdline),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, message_character),
        core::mem::size_of::<unsafe extern "C" fn(i32)>(),
        core::mem::offset_of!(OptionHost, message_text),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, i32, i32, bool) -> i32>(),
        core::mem::offset_of!(OptionHost, commandline_ui),
        core::mem::size_of::<unsafe extern "C" fn() -> bool>(),
        core::mem::offset_of!(OptionHost, commandline_ui_position),
        core::mem::size_of::<unsafe extern "C" fn(i32, i32)>(),
        core::mem::offset_of!(OptionHost, stuff_character),
        core::mem::size_of::<unsafe extern "C" fn(i32)>(),
        core::mem::offset_of!(OptionHost, cursor_shape),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, empty_message),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, set_completion_context),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, completion_type_string),
        core::mem::size_of::<unsafe extern "C" fn(i32, *const u8) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, expand_argument),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expand_unsuccessful),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, unicode_width_options),
        core::mem::size_of::<unsafe extern "C" fn() -> crate::unicode::WidthOptions>(),
        core::mem::offset_of!(OptionHost, unicode_property),
        core::mem::size_of::<crate::unicode::Property>(),
        core::mem::offset_of!(OptionHost, expand_prefix),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, option_completion_variables),
        core::mem::size_of::<*const *const c_void>(),
        core::mem::offset_of!(OptionHost, option_silent),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, option_info_message),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, option_verbose),
        core::mem::size_of::<*const i64>(),
        core::mem::offset_of!(OptionHost, option_trailing_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, option_list_kind),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, option_title),
        core::mem::size_of::<unsafe extern "C" fn(i32)>(),
        core::mem::offset_of!(OptionHost, message_advance),
        core::mem::size_of::<unsafe extern "C" fn(i32)>(),
        core::mem::offset_of!(OptionHost, last_set_message),
        core::mem::size_of::<unsafe extern "C" fn(OptionContext)>(),
        core::mem::offset_of!(OptionHost, options_default),
        core::mem::size_of::<unsafe extern "C" fn(i32)>(),
        core::mem::offset_of!(OptionHost, format_option_error),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, *const u8) -> i32>(),
        core::mem::offset_of!(OptionHost, ex_command_index),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, ex_force),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, setlocal_command),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, setglobal_command),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, terminal_names),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *mut *mut u8>(),
        core::mem::offset_of!(OptionHost, fuzzy_string_match),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, *const u8) -> i32>(),
        core::mem::offset_of!(OptionHost, fuzzy_string_convert),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut crate::completion::FuzzyString, *mut *mut *mut u8, i32, bool),
        >(),
        core::mem::offset_of!(OptionHost, menu_names),
        core::mem::size_of::<OptionGetter>(),
        core::mem::offset_of!(OptionHost, reset_highlight_expansion),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, completion_runtime),
        core::mem::size_of::<unsafe extern "C" fn() -> *const CompletionRuntime>(),
        core::mem::offset_of!(OptionHost, expand_selected),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expand_pattern_length),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expand_search_direction),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, expand_column),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, wildmenu_enabled),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, wild_ignore_case),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, popup_height),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, popup_clear),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, popup_display),
        core::mem::size_of::<unsafe extern "C" fn(*mut PopupItem, i32, i32, bool, i32)>(),
        core::mem::offset_of!(OptionHost, popup_undisplay),
        core::mem::size_of::<unsafe extern "C" fn(bool)>(),
        core::mem::offset_of!(OptionHost, popup_visible),
        core::mem::size_of::<unsafe extern "C" fn() -> bool>(),
        core::mem::offset_of!(OptionHost, completion_use_popup),
        core::mem::size_of::<unsafe extern "C" fn(bool) -> bool>(),
        core::mem::offset_of!(OptionHost, completion_match_suffix),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8) -> bool>(),
        core::mem::offset_of!(OptionHost, completion_no_match),
        core::mem::size_of::<unsafe extern "C" fn(*const u8)>(),
        core::mem::offset_of!(OptionHost, completion_too_many),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, completion_beep_flush),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, completion_expression_context),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *const u8, i32)>(),
        core::mem::offset_of!(OptionHost, completion_wildcard_context),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut c_void, *const u8, bool, *mut c_void, *mut i32),
        >(),
        core::mem::offset_of!(OptionHost, completion_add_star),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, usize, i32) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, wildmenu_showing),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, wildmenu_saved_status),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, wildmenu_saved_height),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, menu_key_enter),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, match_user),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8) -> i32>(),
        core::mem::offset_of!(OptionHost, bang_command),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, terminal_command),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, star_literal_contexts),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, star_literal_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, screen),
        core::mem::size_of::<*const crate::screen::ScreenHost>(),
        core::mem::offset_of!(OptionHost, no_search_highlight),
        core::mem::size_of::<unsafe extern "C" fn(bool)>(),
        core::mem::offset_of!(OptionHost, expand_script_context),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, call_user_string),
        core::mem::size_of::<crate::completion::UserExpand>(),
        core::mem::offset_of!(OptionHost, call_user_list),
        core::mem::size_of::<crate::completion::UserExpand>(),
        core::mem::offset_of!(OptionHost, call_user_lua),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut crate::value::Value)>(),
        core::mem::offset_of!(OptionHost, prompt_generation),
        core::mem::size_of::<unsafe extern "C" fn() -> u32>(),
        core::mem::offset_of!(OptionHost, lua_completion_names),
        core::mem::size_of::<
            unsafe extern "C" fn(
                i32,
                *const u8,
                *mut crate::decoration::ApiError,
            ) -> crate::decoration::ApiObject,
        >(),
        core::mem::offset_of!(OptionHost, free_api_object),
        core::mem::size_of::<unsafe extern "C" fn(crate::decoration::ApiObject)>(),
        core::mem::offset_of!(OptionHost, completion_syntax),
        core::mem::size_of::<*const crate::syntax::SyntaxHost>(),
        core::mem::offset_of!(OptionHost, completion_skip_vimgrep),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, *mut *mut u8, *mut i32) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, completion_next_command),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, completion_find_context),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, completion_find_files),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, *mut *mut *mut u8, *mut i32) -> i32>(),
        core::mem::offset_of!(OptionHost, completion_wildcards_eval),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32,
        >(),
        core::mem::offset_of!(OptionHost, completion_initialize),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, completion_current_line),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, completion_word_end),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, completion_exact_text),
        core::mem::size_of::<u32>(),
        core::mem::offset_of!(OptionHost, completion_error_off),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, completion_message_silent),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, completion_ignore_case),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, completion_smart_case),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, completion_search),
        core::mem::size_of::<*const crate::search::patterns::SearchHost>(),
        core::mem::offset_of!(OptionHost, completion_free_regex),
        core::mem::size_of::<unsafe extern "C" fn(*mut crate::regex::Prog)>(),
        core::mem::offset_of!(OptionHost, completion_generics),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut usize) -> *const crate::completion::GenericCompletion,
        >(),
        core::mem::offset_of!(OptionHost, completion_special_contexts),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, completion_help_tags),
        core::mem::size_of::<
            unsafe extern "C" fn(*const u8, *mut i32, *mut *mut *mut u8, bool) -> i32,
        >(),
        core::mem::offset_of!(OptionHost, completion_cleanup_help),
        core::mem::size_of::<unsafe extern "C" fn(i32, *mut *mut u8)>(),
        core::mem::offset_of!(OptionHost, completion_tags),
        core::mem::size_of::<unsafe extern "C" fn(bool, *mut u8, *mut i32, *mut *mut *mut u8) -> i32>(
        ),
        core::mem::offset_of!(OptionHost, completion_runtime_dir),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut u8, i32, *mut i32, *mut *mut *mut u8, *mut *mut u8) -> i32,
        >(),
        core::mem::offset_of!(OptionHost, completion_packadd),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, *mut i32, *mut *mut *mut u8) -> i32>(),
        core::mem::offset_of!(OptionHost, completion_runtime_command),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, *mut i32, *mut *mut *mut u8) -> i32>(),
        core::mem::offset_of!(OptionHost, completion_lua_matches),
        core::mem::size_of::<unsafe extern "C" fn(*mut i32, *mut *mut *mut u8) -> i32>(),
        core::mem::offset_of!(OptionHost, completion_mappings),
        core::mem::size_of::<
            unsafe extern "C" fn(
                *mut u8,
                *mut crate::regex::Match,
                *mut i32,
                *mut *mut *mut u8,
            ) -> i32,
        >(),
        core::mem::offset_of!(OptionHost, completion_argopt),
        core::mem::size_of::<
            unsafe extern "C" fn(
                *mut u8,
                *mut c_void,
                *mut crate::regex::Match,
                *mut *mut *mut u8,
                *mut i32,
            ) -> i32,
        >(),
        core::mem::offset_of!(OptionHost, completion_search_origin),
        core::mem::size_of::<unsafe extern "C" fn() -> *const crate::value::mbyte::Position>(),
        core::mem::offset_of!(OptionHost, completion_search_last),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, completion_line_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, completion_interrupt),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, completion_character_available),
        core::mem::size_of::<unsafe extern "C" fn() -> bool>(),
        core::mem::offset_of!(OptionHost, completion_peek_character),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, completion_wildcards),
        core::mem::size_of::<
            unsafe extern "C" fn(i32, *mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32,
        >(),
        core::mem::offset_of!(OptionHost, completion_hash_insert),
        core::mem::size_of::<
            unsafe extern "C" fn(
                *mut crate::hashtab::HashTable,
                *mut crate::hashtab::HashItem,
                *mut u8,
                usize,
            ),
        >(),
        core::mem::offset_of!(OptionHost, cmdline_clear_eos),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdline_message_check),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdline_paste_mode),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, cmdline_no_abbreviation),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, cmdline_check_abbreviation),
        core::mem::size_of::<unsafe extern "C" fn(i32, *mut u8, i32, i32) -> bool>(),
        core::mem::offset_of!(OptionHost, cmdline_wildmode),
        core::mem::size_of::<*const *mut u8>(),
        core::mem::offset_of!(OptionHost, cmdline_wildmode_flags),
        core::mem::size_of::<*mut u8>(),
        core::mem::offset_of!(OptionHost, cmdline_wildmode_values),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, cmdline_special_ui),
        core::mem::size_of::<unsafe extern "C" fn(i32, bool, i32)>(),
        core::mem::offset_of!(OptionHost, cmdline_prompt_text),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, i32, bool)>(),
        core::mem::offset_of!(OptionHost, completion_command_ids),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, completion_ex_command),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, completion_command_lookup),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, usize) -> i32>(),
        core::mem::offset_of!(OptionHost, completion_user_command),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut c_void, *mut u8, *mut i32, *mut c_void, *mut i32) -> *mut u8,
        >(),
        core::mem::offset_of!(OptionHost, completion_display_text),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, i32, bool) -> i32>(),
        core::mem::offset_of!(OptionHost, completion_display_long),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, i32)>(),
        core::mem::offset_of!(OptionHost, completion_display_plain),
        core::mem::size_of::<unsafe extern "C" fn(*const u8)>(),
        core::mem::offset_of!(OptionHost, completion_directory_highlight),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, completion_title_highlight),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, completion_environment_save),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, bool) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, completion_halve_backslash),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, completion_is_directory),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> bool>(),
        core::mem::offset_of!(OptionHost, completion_home_display),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, *mut u8, usize)>(),
        core::mem::offset_of!(OptionHost, completion_text_width),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> i32>(),
        core::mem::offset_of!(OptionHost, completion_message_didany),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, completion_ui_flush),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, completion_message_kind),
        core::mem::size_of::<unsafe extern "C" fn(*const u8)>(),
        core::mem::offset_of!(OptionHost, completion_lua_pattern),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, cmdline_edit_key),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut i32>(),
        core::mem::offset_of!(OptionHost, cmdline_edit_option),
        core::mem::size_of::<*const *mut u8>(),
        core::mem::offset_of!(OptionHost, cmdline_printable),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> bool>(),
        core::mem::offset_of!(OptionHost, search_parse_initialize),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut u8)>(),
        core::mem::offset_of!(OptionHost, search_parse_modifiers),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut c_void, *mut *const u8, *mut c_void, bool) -> i32,
        >(),
        core::mem::offset_of!(OptionHost, search_skip_range),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, *mut i32) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, search_parse_address),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut *const u8, bool) -> i32>(),
        core::mem::offset_of!(OptionHost, search_address_offsets),
        core::mem::size_of::<*const usize>(),
        core::mem::offset_of!(OptionHost, search_incstate_offsets),
        core::mem::size_of::<unsafe extern "C" fn() -> *const usize>(),
        core::mem::offset_of!(OptionHost, search_incremental),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, search_match_lines),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, search_match_end),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, search_view_offsets),
        core::mem::size_of::<unsafe extern "C" fn() -> *const usize>(),
        core::mem::offset_of!(OptionHost, search_highlight_match),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, search_highlight_option),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, search_highlight_disabled),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, search_time_limit),
        core::mem::size_of::<unsafe extern "C" fn(i64) -> u64>(),
        core::mem::offset_of!(OptionHost, search_busy_start),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, search_busy_stop),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, search_valid_cursor),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, search_message_start),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, completion_expression),
        core::mem::size_of::<*const crate::value::expression::ExpressionHost>(),
        core::mem::offset_of!(OptionHost, completion_type_context),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> i32>(),
        core::mem::offset_of!(OptionHost, completion_type_error),
        core::mem::size_of::<unsafe extern "C" fn(*const u8)>(),
        core::mem::offset_of!(OptionHost, completion_menu_context),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *const u8, *mut u8, bool) -> *mut u8>(
        ),
        core::mem::offset_of!(OptionHost, completion_sign_context),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut u8)>(),
        core::mem::offset_of!(OptionHost, completion_runtime_context),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *const u8)>(),
        core::mem::offset_of!(OptionHost, completion_sign_type),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, completion_original_line),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut u8>(),
        core::mem::offset_of!(OptionHost, script_getline),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, script_skip),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, script_heredoc),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut c_void, *mut u8, bool) -> *mut crate::value::List,
        >(),
        core::mem::offset_of!(OptionHost, cmdline_trigger_key),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, cmdline_insert_typeahead),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, i32, i32, bool, bool) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_remap_none),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, buffer_equal_program),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_find_function),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, equal_program_global),
        core::mem::size_of::<*const *mut u8>(),
        core::mem::offset_of!(OptionHost, find_function_global),
        core::mem::size_of::<*const *mut u8>(),
        core::mem::offset_of!(OptionHost, option_write_header),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut c_void, i32, *const u8, *const u8, *const u8) -> i32,
        >(),
        core::mem::offset_of!(OptionHost, option_write_number),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, i64) -> i32>(),
        core::mem::offset_of!(OptionHost, option_write_text),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *const u8) -> i32>(),
        core::mem::offset_of!(OptionHost, option_write_eol),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void) -> i32>(),
        core::mem::offset_of!(OptionHost, option_write_line),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut u8) -> i32>(),
        core::mem::offset_of!(OptionHost, option_write_escaped),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *const u8, i32) -> i32>(),
        core::mem::offset_of!(OptionHost, option_guard_indices),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, option_fold_fields),
        core::mem::size_of::<*const OptionFoldField>(),
        core::mem::offset_of!(OptionHost, buffer_copy_operations),
        core::mem::size_of::<unsafe extern "C" fn(*mut usize) -> *const BufferOptionOperation>(),
        core::mem::offset_of!(OptionHost, buffer_copy_callback),
        core::mem::size_of::<unsafe extern "C" fn(i32, *mut c_void)>(),
        core::mem::offset_of!(OptionHost, buffer_context_bytes),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_encoding),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_hidden),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, fileformat_global),
        core::mem::size_of::<*const *mut u8>(),
        core::mem::offset_of!(OptionHost, buffer_swap_context),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, buffer_swap_flags),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, buffer_no_swap),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, buffer_tabstop_global),
        core::mem::size_of::<*const i64>(),
        core::mem::offset_of!(OptionHost, buffer_tabstop_value),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, variable_tabstops_global),
        core::mem::size_of::<*const *mut u8>(),
        core::mem::offset_of!(OptionHost, modifiable_global),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, buffer_help_contexts),
        core::mem::size_of::<*const usize>(),
        core::mem::offset_of!(OptionHost, buffer_help_indices),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, buffer_keyword_option),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, command_state_offsets),
        core::mem::size_of::<unsafe extern "C" fn() -> *const usize>(),
        core::mem::offset_of!(OptionHost, command_safe_state),
        core::mem::size_of::<unsafe extern "C" fn(bool)>(),
        core::mem::offset_of!(OptionHost, command_normal_busy),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, command_stuff_empty),
        core::mem::size_of::<unsafe extern "C" fn() -> bool>(),
        core::mem::offset_of!(OptionHost, command_typeahead_length),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, command_redirect_off),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, command_quit_more),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, command_did_error),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, command_wild_key),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, command_language_mapping),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, i32, bool) -> bool>(),
        core::mem::offset_of!(OptionHost, command_mouse_release_keys),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, command_cursor_event),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, command_changed_event),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, command_has_event),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> bool>(),
        core::mem::offset_of!(OptionHost, command_preview_option),
        core::mem::size_of::<*const *mut u8>(),
        core::mem::offset_of!(OptionHost, command_peek_any),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, command_evaluator),
        core::mem::size_of::<*const crate::value::expression::evaluator::EvaluatorHost>(),
        core::mem::offset_of!(OptionHost, command_try_enter),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, command_try_leave),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut crate::decoration::ApiError)>(),
        core::mem::offset_of!(OptionHost, command_clear_error),
        core::mem::size_of::<unsafe extern "C" fn(*mut crate::decoration::ApiError)>(),
        core::mem::offset_of!(OptionHost, command_error_highlight),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, preview_undo_fields),
        core::mem::size_of::<unsafe extern "C" fn() -> *const usize>(),
        core::mem::offset_of!(OptionHost, cmdline_arena_array),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut crate::ui::Arena, usize) -> crate::decoration::ApiArray,
        >(),
        core::mem::offset_of!(OptionHost, cmdline_arena_alloc),
        core::mem::size_of::<unsafe extern "C" fn(*mut crate::ui::Arena, usize, bool) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, cmdline_arena_finish),
        core::mem::size_of::<unsafe extern "C" fn(*mut crate::ui::Arena) -> *mut c_void>(),
        core::mem::offset_of!(OptionHost, cmdline_arena_free),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, cmdline_show_event),
        core::mem::size_of::<
            unsafe extern "C" fn(
                crate::decoration::ApiArray,
                i64,
                crate::decoration::ApiString,
                crate::decoration::ApiString,
                i64,
                i64,
                i64,
            ),
        >(),
        core::mem::offset_of!(OptionHost, cmdline_valid_register),
        core::mem::size_of::<unsafe extern "C" fn(i32, bool) -> bool>(),
        core::mem::offset_of!(OptionHost, cmdline_special_register),
        core::mem::size_of::<unsafe extern "C" fn(i32, *mut *mut u8, *mut bool, bool) -> bool>(),
        core::mem::offset_of!(OptionHost, cmdline_register_paste),
        core::mem::size_of::<unsafe extern "C" fn(i32, bool, bool) -> bool>(),
        core::mem::offset_of!(OptionHost, cmdline_paste_breakcheck),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdline_word_character),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> bool>(),
        core::mem::offset_of!(OptionHost, cmdline_compare_insensitive),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, *const u8, usize) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_history_length),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_history_index),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *mut i32>(),
        core::mem::offset_of!(OptionHost, cmdline_history_entries),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *mut c_void>(),
        core::mem::offset_of!(OptionHost, cmdline_history_layout),
        core::mem::size_of::<*const usize>(),
        core::mem::offset_of!(OptionHost, cmdline_history_keys),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, cmdline_no_mapping),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, cmdline_allow_keys),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, cmdline_plain_character),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_unget_character),
        core::mem::size_of::<unsafe extern "C" fn(i32)>(),
        core::mem::offset_of!(OptionHost, cmdline_expression_register),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_expression_line),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut u8>(),
        core::mem::offset_of!(OptionHost, cmdline_aborting),
        core::mem::size_of::<unsafe extern "C" fn() -> bool>(),
        core::mem::offset_of!(OptionHost, cmdline_error_displayed),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, cmdline_delete_keys),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, cmdline_word_class),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> i32>(),
        core::mem::offset_of!(OptionHost, completion_command_context),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, completion_presearch_offset),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, completion_original_slot),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut *mut u8>(),
        core::mem::offset_of!(OptionHost, completion_external_wildmenu),
        core::mem::size_of::<unsafe extern "C" fn() -> bool>(),
        core::mem::offset_of!(OptionHost, cmdline_popup_check_clear),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdpreview_buffer_number),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_create_buffer),
        core::mem::size_of::<
            unsafe extern "C" fn(bool, bool, *mut crate::decoration::ApiError) -> i64,
        >(),
        core::mem::offset_of!(OptionHost, cmdpreview_prepare_buffer),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut c_void)>(),
        core::mem::offset_of!(OptionHost, cmdpreview_restore_buffer),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, cmdpreview_rename_buffer),
        core::mem::size_of::<unsafe extern "C" fn(*const u8) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_buffer_handle),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, cmdpreview_textwidth),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, cmdpreview_height),
        core::mem::size_of::<*const i64>(),
        core::mem::offset_of!(OptionHost, cmdpreview_fold_enabled),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, cmdpreview_enter_flags),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_goto_buffer),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_first_buffer),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_state_layout),
        core::mem::size_of::<unsafe extern "C" fn() -> *const usize>(),
        core::mem::offset_of!(OptionHost, cmdpreview_modifiers),
        core::mem::size_of::<*mut c_void>(),
        core::mem::offset_of!(OptionHost, cmdpreview_save_search),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdpreview_restore_search),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdpreview_clear_undo),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, cmdpreview_no_swap),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_namespace),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_clear_marks),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, u32, i32, i32, i32, i32) -> bool>(),
        core::mem::offset_of!(OptionHost, cmdpreview_undo_forget),
        core::mem::size_of::<unsafe extern "C" fn(i32, bool) -> bool>(),
        core::mem::offset_of!(OptionHost, cmdpreview_free_blocks),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, cmdpreview_undo_next),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, cmdpreview_parse),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut *mut u8, *mut c_void, *mut c_void, *mut *const u8) -> bool,
        >(),
        core::mem::offset_of!(OptionHost, cmdpreview_execute),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut c_void, bool) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_undo_modifiers),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, cmdpreview_dispatch_layout),
        core::mem::size_of::<unsafe extern "C" fn() -> *const usize>(),
        core::mem::offset_of!(OptionHost, cmdpreview_errors_off),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_errors_silent),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_block_events),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdpreview_unblock_events),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdpreview_option_index),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_namespace_slot),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut i32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_create_namespace),
        core::mem::size_of::<unsafe extern "C" fn(crate::decoration::ApiString) -> i64>(),
        core::mem::offset_of!(OptionHost, cmdpreview_preview_flag),
        core::mem::size_of::<u32>(),
        core::mem::offset_of!(OptionHost, cmdpreview_range_flag),
        core::mem::size_of::<u32>(),
        core::mem::offset_of!(OptionHost, cmdline_structure_size),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, cmdline_prompt_sequence),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut u32>(),
        core::mem::offset_of!(OptionHost, cmdline_block),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut crate::decoration::ApiArray>(),
        core::mem::offset_of!(OptionHost, cmdline_block_append_event),
        core::mem::size_of::<unsafe extern "C" fn(crate::decoration::ApiArray)>(),
        core::mem::offset_of!(OptionHost, cmdline_block_show_event),
        core::mem::size_of::<unsafe extern "C" fn(crate::decoration::ApiArray)>(),
        core::mem::offset_of!(OptionHost, cmdline_expression_parser_init),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void)>(),
        core::mem::offset_of!(OptionHost, cmdline_expression_parse),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut c_void, i32) -> crate::completion::CommandExprAst,
        >(),
        core::mem::offset_of!(OptionHost, cmdline_expression_ast_free),
        core::mem::size_of::<unsafe extern "C" fn(crate::completion::CommandExprAst)>(),
        core::mem::offset_of!(OptionHost, cmdline_expression_parser_destroy),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, cmdline_colored_vector),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, cmdline_expression_flags),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, cmdline_color_previous_prompt),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut u32>(),
        core::mem::offset_of!(OptionHost, cmdline_color_previous_errors),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut i32>(),
        core::mem::offset_of!(OptionHost, cmdline_color_interrupted),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut bool>(),
        core::mem::offset_of!(OptionHost, cmdline_color_cache_prompt),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, cmdline_color_cache_text),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, cmdline_color_error_limit),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_color_global_dictionary),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut crate::value::Dict>(),
        core::mem::offset_of!(OptionHost, cmdline_color_utf8_lengths),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, cmdline_color_error),
        core::mem::size_of::<unsafe extern "C" fn(i32, i32, i64, i64, i64, i32, *const u8)>(),
        core::mem::offset_of!(OptionHost, cmdline_last_pattern),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut u8>(),
        core::mem::offset_of!(OptionHost, cmdline_last_pattern_length),
        core::mem::size_of::<unsafe extern "C" fn() -> usize>(),
        core::mem::offset_of!(OptionHost, cmdline_position_increase),
        core::mem::size_of::<unsafe extern "C" fn(*mut crate::value::mbyte::Position) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_position_decrease),
        core::mem::size_of::<unsafe extern "C" fn(*mut crate::value::mbyte::Position) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_error_beep),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, completion_argument_flags),
        core::mem::size_of::<*const u32>(),
        core::mem::offset_of!(OptionHost, completion_argument_commands),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, completion_ex_argument_flags),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, completion_is_user_command),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> bool>(),
        core::mem::offset_of!(OptionHost, completion_command_flags),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> u32>(),
        core::mem::offset_of!(OptionHost, completion_skip_command_arg),
        core::mem::size_of::<unsafe extern "C" fn(*mut u8, bool) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, completion_status),
        core::mem::size_of::<*const crate::statusline::StatusHost>(),
        core::mem::offset_of!(OptionHost, completion_first_match),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut i32>(),
        core::mem::offset_of!(OptionHost, completion_max_character_bytes),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, completion_translate_byte),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, completion_message_scroll_up),
        core::mem::size_of::<unsafe extern "C" fn(bool, bool)>(),
        core::mem::offset_of!(OptionHost, completion_message_grid_view),
        core::mem::size_of::<*mut c_void>(),
        core::mem::offset_of!(OptionHost, completion_default_grid_view),
        core::mem::size_of::<*mut c_void>(),
        core::mem::offset_of!(OptionHost, completion_grid_puts),
        core::mem::size_of::<unsafe extern "C" fn(i32, *const u8, i32, i32) -> i32>(),
        core::mem::offset_of!(OptionHost, completion_selected_highlight),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, cmdline_register_executing),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, cmdline_get_character),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_parse_completion),
        core::mem::size_of::<
            unsafe extern "C" fn(*const u8, i32, *mut i32, *mut u32, *mut *mut u8) -> i32,
        >(),
        core::mem::offset_of!(OptionHost, cmdline_echo_highlight),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_message_puts_len),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, isize, i32, bool)>(),
        core::mem::offset_of!(OptionHost, cmdline_message_didout),
        core::mem::size_of::<*mut bool>(),
        core::mem::offset_of!(OptionHost, cmdline_stuff_read_buffer),
        core::mem::size_of::<unsafe extern "C" fn(*const u8)>(),
        core::mem::offset_of!(OptionHost, cmdline_input_options_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, completion_scripts),
        core::mem::size_of::<*const crate::garray::GArray>(),
        core::mem::offset_of!(OptionHost, completion_script_name_offset),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, completion_context_rules),
        core::mem::size_of::<*const crate::completion::CommandContextRule>(),
        core::mem::offset_of!(OptionHost, completion_context_rule_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, completion_context_user_commands),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, completion_tagfile_flag),
        core::mem::size_of::<u32>(),
        core::mem::offset_of!(OptionHost, completion_autocmd_context),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *mut u8, bool) -> *mut u8>(),
        core::mem::offset_of!(OptionHost, completion_user_context),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *const u8) -> *const u8>(),
        core::mem::offset_of!(OptionHost, completion_user_argument_context),
        core::mem::size_of::<
            unsafe extern "C" fn(*const u8, *const u8, u32, i32, *mut c_void, bool) -> *const u8,
        >(),
        core::mem::offset_of!(OptionHost, completion_map_context),
        core::mem::size_of::<
            unsafe extern "C" fn(*mut c_void, *mut u8, *mut u8, bool, bool, bool, i32) -> *mut u8,
        >(),
        core::mem::offset_of!(OptionHost, completion_profile_context),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void, *const u8)>(),
        core::mem::offset_of!(OptionHost, cmdline_execute_keys),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, cmdline_execute_layout),
        core::mem::size_of::<unsafe extern "C" fn() -> *const usize>(),
        core::mem::offset_of!(OptionHost, cmdline_key_stuffed),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, cmdline_global_busy),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, cmdline_popup_finish),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, cmdline_handle_event),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdline_execute_command),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdline_execute_lua),
        core::mem::size_of::<unsafe extern "C" fn(bool, bool) -> bool>(),
        core::mem::offset_of!(OptionHost, cmdline_init_search),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, cmdline_leave_pre),
        core::mem::size_of::<unsafe extern "C" fn(i32, i32)>(),
        core::mem::offset_of!(OptionHost, cmdline_digraph),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_abbreviation_offset),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, cmdline_escape_option),
        core::mem::size_of::<u8>(),
        core::mem::offset_of!(OptionHost, cmdline_rtl),
        core::mem::size_of::<*const bool>(),
        core::mem::offset_of!(OptionHost, cmdline_key_rules),
        core::mem::size_of::<*const crate::completion::CommandKeyRule>(),
        core::mem::offset_of!(OptionHost, cmdline_key_rule_count),
        core::mem::size_of::<usize>(),
        core::mem::offset_of!(OptionHost, cmdline_modifier_mask),
        core::mem::size_of::<*mut i32>(),
        core::mem::offset_of!(OptionHost, cmdline_mode_changed),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdline_clipboard_provider),
        core::mem::size_of::<unsafe extern "C" fn() -> bool>(),
        core::mem::offset_of!(OptionHost, cmdline_literal),
        core::mem::size_of::<unsafe extern "C" fn(bool) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_get_digraph),
        core::mem::size_of::<unsafe extern "C" fn(bool) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_composing_first),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> bool>(),
        core::mem::offset_of!(OptionHost, cmdline_allow_reverse),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, cmdline_level),
        core::mem::size_of::<unsafe extern "C" fn() -> *mut i32>(),
        core::mem::offset_of!(OptionHost, cmdline_enter_layout),
        core::mem::size_of::<unsafe extern "C" fn() -> *const usize>(),
        core::mem::offset_of!(OptionHost, cmdline_recursion_error),
        core::mem::size_of::<*const u8>(),
        core::mem::offset_of!(OptionHost, cmdline_grid_validate),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdline_text_start),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdline_text_end),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdline_history_initialize),
        core::mem::size_of::<unsafe extern "C" fn()>(),
        core::mem::offset_of!(OptionHost, cmdline_history_type),
        core::mem::size_of::<unsafe extern "C" fn(i32) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdline_history_add),
        core::mem::size_of::<unsafe extern "C" fn(i32, *const u8, usize, bool, i32)>(),
        core::mem::offset_of!(OptionHost, cmdline_enter_constants),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, cmdline_enter_event),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, cmdline_leave_event),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, cmdline_set_variable_character),
        core::mem::size_of::<unsafe extern "C" fn(i32)>(),
        core::mem::offset_of!(OptionHost, cmdline_state_enter),
        core::mem::size_of::<unsafe extern "C" fn(*mut c_void)>(),
        core::mem::offset_of!(OptionHost, cmdline_last_command),
        core::mem::size_of::<*mut *mut u8>(),
        core::mem::offset_of!(OptionHost, cmdline_tabline),
        core::mem::size_of::<*const *mut u8>(),
        core::mem::offset_of!(OptionHost, cmdline_ui_hide),
        core::mem::size_of::<unsafe extern "C" fn(bool)>(),
        core::mem::offset_of!(OptionHost, cmdline_shell_backslashes),
        core::mem::size_of::<bool>(),
        core::mem::offset_of!(OptionHost, cmdwin_height),
        core::mem::size_of::<*const i64>(),
        core::mem::offset_of!(OptionHost, cmdwin_hide_popup),
        core::mem::size_of::<unsafe extern "C" fn(bool)>(),
        core::mem::offset_of!(OptionHost, cmdwin_constants),
        core::mem::size_of::<*const i32>(),
        core::mem::offset_of!(OptionHost, cmdwin_add_mapping),
        core::mem::size_of::<unsafe extern "C" fn(*const u8, *const u8, i32, bool)>(),
        core::mem::offset_of!(OptionHost, cmdwin_append_line),
        core::mem::size_of::<unsafe extern "C" fn(i32, *mut u8, i32, bool) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdwin_replace_line),
        core::mem::size_of::<unsafe extern "C" fn(i32, *mut u8, bool) -> i32>(),
        core::mem::offset_of!(OptionHost, cmdwin_trigger_event),
        core::mem::size_of::<unsafe extern "C" fn(i32, bool)>(),
        core::mem::offset_of!(OptionHost, cmdwin_save_batch),
        core::mem::size_of::<unsafe extern "C" fn() -> i32>(),
        core::mem::offset_of!(OptionHost, cmdwin_restore_batch),
        core::mem::size_of::<unsafe extern "C" fn(i32)>(),
        core::mem::offset_of!(OptionHost, cmdwin_normal_enter),
        core::mem::size_of::<unsafe extern "C" fn(bool, bool)>(),
        core::mem::offset_of!(OptionHost, cmdwin_changed_error),
        core::mem::size_of::<unsafe extern "C" fn() -> *const u8>(),
        core::mem::offset_of!(OptionHost, cmdline_no_script_id),
        core::mem::size_of::<i32>(),
        core::mem::offset_of!(OptionHost, table),
        core::mem::size_of::<*const lifecycle::LifecycleHost>(),
        core::mem::size_of::<OptionValue>(),
        core::mem::align_of::<OptionValue>(),
        core::mem::size_of::<OptionString>(),
        core::mem::align_of::<OptionString>(),
    ];
    if capacity >= layout.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(layout.as_ptr(), out, layout.len());
        }
    }
    layout.len()
}

pub mod lifecycle;
#[inline]
unsafe fn option_ptr(h: &OptionHost, index: i32) -> *mut c_void {
    unsafe {
        if h.table.is_null() {
            (h.option)(index)
        } else {
            lifecycle::reovim_get_option(index, h.table)
        }
    }
}

pub mod strings;

pub mod initial;

pub mod lookup;

pub mod startup;

impl OptionHost {
    #[inline]
    pub(crate) unsafe fn height(&self, a0: i32) {
        unsafe {
            crate::value::window::reovim_win_setheight_win(
                a0,
                *(*self.windows).current_win,
                self.windows,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn width(&self, a0: i32) {
        unsafe {
            crate::value::window::reovim_win_setwidth_win(
                a0,
                *(*self.windows).current_win,
                self.windows,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn parse_cursor_shape(&self, a0: i32) -> *const u8 {
        unsafe {
            crate::cursor::shape::reovim_parse_shape_opt(
                a0,
                (*(*(*(*(*(*self.windows).mouse).viewport).screen).messages).ui).shape,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn set_mouse(&self) {
        unsafe { crate::cursor::mouse::reovim_setmouse((*self.windows).mouse) }
    }
    #[inline]
    pub(crate) unsafe fn set_winbar(&self, a0: bool) {
        unsafe { crate::value::window::reovim_set_winbar(a0, self.windows) }
    }
    #[inline]
    pub(crate) unsafe fn command_height(&self) {
        unsafe { crate::value::window::reovim_command_height(self.windows) }
    }
    #[inline]
    pub(crate) unsafe fn search_cursor_character(&self) -> i32 {
        unsafe { crate::cursor::reovim_gchar_cursor((*(*(*self.windows).mouse).viewport).cursor) }
    }
    #[inline]
    pub(crate) unsafe fn search_cursor_text(&self) -> *mut u8 {
        unsafe {
            crate::cursor::reovim_get_cursor_pos_ptr((*(*(*self.windows).mouse).viewport).cursor)
        }
    }
    #[inline]
    pub(crate) unsafe fn equalize_window(&self, a0: *mut c_void) {
        unsafe { crate::value::window::reovim_win_equal(a0, false, 0, self.windows) }
    }
    pub(crate) unsafe fn advance_column(&self, a0: *mut c_void, a1: i32) -> bool {
        unsafe {
            let mut scratch =
                core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
            crate::cursor::reovim_coladvance(
                a0,
                a1,
                scratch.as_mut_ptr().cast(),
                (*(*(*self.windows).mouse).viewport).cursor,
            ) != 0
        }
    }
    #[inline]
    pub(crate) unsafe fn minimum_rows(&self, a0: *mut c_void) -> i32 {
        unsafe { crate::value::window::control::min_rows(&*self.windows, a0) }
    }
    #[inline]
    pub(crate) unsafe fn search_changed_line(&self, a0: *mut c_void) {
        unsafe {
            crate::cursor::viewport::reovim_changed_cline_bef_curs(
                a0,
                (*(*self.windows).mouse).viewport,
            )
        }
    }
}

impl OptionHost {
    #[inline]
    pub(crate) unsafe fn check_colorcolumn(&self, a0: *mut c_void) {
        unsafe {
            let _ =
                crate::value::window::reovim_check_colorcolumn(core::ptr::null(), a0, self.windows);
        }
    }
    #[inline]
    pub(crate) unsafe fn changed_window_settings(&self, a0: *mut c_void) {
        unsafe {
            crate::cursor::viewport::reovim_changed_window_setting(
                a0,
                (*(*self.windows).mouse).viewport,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn default_scroll(&self, a0: *mut c_void) -> i64 {
        unsafe { crate::value::window::control::default_scroll(&*self.windows, a0) }
    }
    pub(crate) unsafe fn search_column_advance(&self, a0: *mut c_void, a1: i32) -> i32 {
        unsafe {
            let mut scratch =
                core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
            crate::cursor::reovim_coladvance(
                a0,
                a1,
                scratch.as_mut_ptr().cast(),
                (*(*(*self.windows).mouse).viewport).cursor,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_valid_window(&self, a0: *mut c_void) -> bool {
        unsafe { crate::value::window::control::valid_window(&*self.windows, a0) }
    }
    #[inline]
    pub(crate) unsafe fn cmdwin_last_window(&self, a0: *mut c_void) -> bool {
        unsafe { crate::value::window::control::last_window(&*self.windows, a0) }
    }
}
