//! Compile-time values of the former `OptionHost` offset and scalar fields (Phase 3B Wave 2).
//! Each was filled with the literal below by the `reovim_option_host` initializer; the doc comment
//! names the C expression it equals (`tests/options_window_offset_const_verify.py`).

/// `sizeof(reovim_status_option_error)`
pub(crate) const STATUS_ERROR_CAPACITY: usize = 80;
/// `offsetof(win_T,w_p_scl)`
pub(crate) const WINDOW_SIGN_OPTION: usize = 1144;
/// `offsetof(win_T,w_minscwidth)`
pub(crate) const WINDOW_MIN_SIGN_WIDTH: usize = 676;
/// `offsetof(win_T,w_maxscwidth)`
pub(crate) const WINDOW_MAX_SIGN_WIDTH: usize = 680;
/// `offsetof(win_T,w_scwidth)`
pub(crate) const WINDOW_SIGN_WIDTH: usize = 672;
/// `kOptViewoptions`
pub(crate) const VIEW_INDEX: i32 = 342;
/// `kOptSessionoptions`
pub(crate) const SESSION_INDEX: i32 = 253;
/// `kOptFileformats`
pub(crate) const FILEFORMATS_INDEX: i32 = 95;
/// `kOptFileformat`
pub(crate) const FILEFORMAT_INDEX: i32 = 94;
/// `offsetof(vimoption_T,flags)`
pub(crate) const OPTION_FLAGS: usize = 16;
/// `offsetof(vimoption_T,flags_var)`
pub(crate) const OPTION_FLAGS_VAR: usize = 40;
/// `offsetof(vimoption_T,values)`
pub(crate) const OPTION_VALUES: usize = 80;
/// `offsetof(vimoption_T,values_len)`
pub(crate) const OPTION_VALUES_LEN: usize = 88;
/// `ARRAY_SIZE(reovim_string_option_indices)`
pub(crate) const STRING_OPTION_COUNT: usize = 17;
/// `kOptAmbiwidth`
pub(crate) const AMBIWIDTH_INDEX: i32 = 2;
/// `offsetof(win_T,w_p_briopt)`
pub(crate) const WINDOW_BRIOPT: usize = 816;
/// `offsetof(win_T,w_briopt_list)`
pub(crate) const WINDOW_BRIOPT_LIST: usize = 4112;
/// `offsetof(win_T,w_nrwidth_line_count)`
pub(crate) const WINDOW_NRWIDTH_LINES: usize = 10912;
/// `offsetof(buf_T,b_p_cot)`
pub(crate) const BUFFER_COMPLETE: usize = 10240;
/// `offsetof(buf_T,b_cot_flags)`
pub(crate) const BUFFER_COMPLETE_FLAGS: usize = 10248;
/// `offsetof(win_T,w_p_culopt)`
pub(crate) const WINDOW_CURSORLINE_OPTION: usize = 1048;
/// `offsetof(win_T,w_p_sbr)`
pub(crate) const WINDOW_SHOWBREAK: usize = 1064;
/// `offsetof(buf_T,terminal)`
pub(crate) const BUFFER_TERMINAL: usize = 12480;
/// `offsetof(exarg_T,force_ff)`
pub(crate) const COMMAND_FORCE_FORMAT: usize = 144;
/// `offsetof(exarg_T,force_bin)`
pub(crate) const COMMAND_FORCE_BINARY: usize = 132;
/// `offsetof(win_T,w_p_so)`
pub(crate) const WINDOW_SCROLLOFF: usize = 1160;
/// `offsetof(buf_T,b_p_bkc)`
pub(crate) const BUFFER_BACKUPCOPY: usize = 10120;
/// `offsetof(buf_T,b_bkc_flags)`
pub(crate) const BUFFER_BACKUP_FLAGS: usize = 10128;
/// `offsetof(buf_T,b_p_tc)`
pub(crate) const BUFFER_TAGCASE: usize = 10864;
/// `offsetof(buf_T,b_tc_flags)`
pub(crate) const BUFFER_TAG_FLAGS: usize = 10872;
/// `offsetof(buf_T,b_p_vsts_array)`
pub(crate) const BUFFER_SOFT_TABSTOPS: usize = 10760;
/// `offsetof(buf_T,b_p_vts_array)`
pub(crate) const BUFFER_TABSTOPS: usize = 10784;
/// `offsetof(win_T,w_p_ve)`
pub(crate) const WINDOW_VIRTUALEDIT: usize = 960;
/// `offsetof(win_T,w_ve_flags)`
pub(crate) const WINDOW_VIRTUAL_FLAGS: usize = 968;
/// `offsetof(win_T,w_virtcol)`
pub(crate) const WINDOW_VIRTUAL_COLUMN: usize = 596;
/// `offsetof(synblock_T,b_p_spo_flags)`
pub(crate) const SYNTAX_SPELL_FLAGS: usize = 1120;
/// `offsetof(vimoption_T,type)`
pub(crate) const OPTION_TYPE: usize = 20;
/// `offsetof(vimoption_T,scope_flags)`
pub(crate) const OPTION_SCOPES: usize = 24;
/// `offsetof(buf_T,b_changed)`
pub(crate) const BUFFER_CHANGED: usize = 208;
/// `K_KENTER`
pub(crate) const KEY_ENTER: i32 = -16715;
/// `offsetof(buf_T,b_p_bl)`
pub(crate) const BUFFER_LISTED: usize = 10172;
/// `offsetof(buf_T,b_modified_was_set)`
pub(crate) const BUFFER_MODIFIED_WAS_SET: usize = 7741;
/// `offsetof(buf_T,b_p_ro)`
pub(crate) const BUFFER_READONLY: usize = 10616;
/// `offsetof(buf_T,b_did_warn)`
pub(crate) const BUFFER_WARNED: usize = 11169;
/// `offsetof(buf_T,b_p_sw)`
pub(crate) const BUFFER_SHIFTWIDTH: usize = 10624;
/// `offsetof(buf_T,b_p_swf)`
pub(crate) const BUFFER_SWAPFILE: usize = 10672;
/// `offsetof(buf_T,b_p_ul)`
pub(crate) const BUFFER_UNDOLEVELS: usize = 10928;
/// `offsetof(buf_T,b_help)`
pub(crate) const BUFFER_HELP: usize = 11170;
/// `offsetof(win_T,w_p_pvw)`
pub(crate) const WINDOW_PREVIEW: usize = 996;
/// `offsetof(win_T,w_p_scb)`
pub(crate) const WINDOW_SCROLLBIND: usize = 1096;
/// `offsetof(win_T,w_p_sms)`
pub(crate) const WINDOW_SMOOTHSCROLL: usize = 1032;
/// `offsetof(win_T,w_p_winbl)`
pub(crate) const WINDOW_BLEND: usize = 1192;
/// `offsetof(win_T,w_p_lcs)`
pub(crate) const WINDOW_LISTCHARS: usize = 1176;
/// `offsetof(win_T,w_p_fcs)`
pub(crate) const WINDOW_FILLCHARS: usize = 1184;
/// `offsetof(buf_T,b_p_ma)`
pub(crate) const BUFFER_MODIFIABLE: usize = 10584;
/// `ARRAY_SIZE(lcs_tab)`
pub(crate) const LIST_CHAR_TABLE_COUNT: usize = 12;
/// `ARRAY_SIZE(fcs_tab)`
pub(crate) const FILL_CHAR_TABLE_COUNT: usize = 21;
/// `offsetof(win_T,w_p_lcs_chars)`
pub(crate) const WINDOW_LIST_CHAR_STATE: usize = 200;
/// `offsetof(win_T,w_p_fcs_chars)`
pub(crate) const WINDOW_FILL_CHAR_STATE: usize = 280;
/// `ARRAY_SIZE(reovim_buffer_strings_before_cino)`
pub(crate) const BUFFER_STRINGS_BEFORE_CINO_COUNT: usize = 29;
/// `ARRAY_SIZE(reovim_buffer_strings_after_cino)`
pub(crate) const BUFFER_STRINGS_AFTER_CINO_COUNT: usize = 28;
/// `offsetof(vimoption_T,immutable)`
pub(crate) const OPTION_IMMUTABLE: usize = 72;
/// `offsetof(vimoption_T,def_val)`
pub(crate) const OPTION_DEFAULT: usize = 112;
/// `MAXPATHL`
pub(crate) const PATH_CAPACITY: usize = 4096;
/// `kOptModeline`
pub(crate) const MODELINE_INDEX: i32 = 191;
/// `kOptAutocomplete`
pub(crate) const AUTOCOMPLETE_INDEX: i32 = 6;
/// `kOptAutoread`
pub(crate) const AUTOREAD_INDEX: i32 = 10;
/// `kOptFsync`
pub(crate) const FSYNC_INDEX: i32 = 118;
/// `kOptScrolloff`
pub(crate) const SCROLLOFF_INDEX: i32 = 247;
/// `kOptSidescrolloff`
pub(crate) const SIDESCROLLOFF_INDEX: i32 = 276;
/// `kOptUndolevels`
pub(crate) const UNDOLEVELS_INDEX: i32 = 333;
/// `offsetof(buf_T,b_p_keymap)`
pub(crate) const BUFFER_KEYMAP: usize = 10792;
/// `offsetof(buf_T,b_p_iminsert)`
pub(crate) const BUFFER_INSERT_MODE: usize = 7840;
/// `offsetof(buf_T,b_p_imsearch)`
pub(crate) const BUFFER_SEARCH_MODE: usize = 7848;
/// `offsetof(buf_T,b_p_bt)`
pub(crate) const BUFFER_TYPE: usize = 10152;
/// `offsetof(buf_T,b_prompt_start)`
pub(crate) const BUFFER_PROMPT_MARK: usize = 11224;
/// `offsetof(win_T,w_p_winhl)`
pub(crate) const WINDOW_HIGHLIGHT: usize = 1168;
/// `offsetof(fmark_T,mark.lnum)`
pub(crate) const MARK_LINE: usize = 0;
/// `offsetof(fmark_T,mark.col)`
pub(crate) const MARK_COLUMN: usize = 4;
/// `offsetof(fmark_T,mark.coladd)`
pub(crate) const MARK_COLUMN_ADD: usize = 8;
/// `offsetof(fmark_T,fnum)`
pub(crate) const MARK_NUMBER: usize = 12;
/// `offsetof(fmark_T,timestamp)`
pub(crate) const MARK_TIMESTAMP: usize = 16;
/// `offsetof(fmark_T,view.topline_offset)`
pub(crate) const MARK_VIEW_TOP: usize = 24;
/// `offsetof(fmark_T,view.skipcol)`
pub(crate) const MARK_VIEW_SKIP: usize = 28;
/// `offsetof(fmark_T,additional_data)`
pub(crate) const MARK_ADDITIONAL: usize = 32;
/// `MAXLNUM`
pub(crate) const MAX_LINE: i32 = 2147483647;
/// `kOptComments`
pub(crate) const COMMENTS_INDEX: i32 = 48;
/// `IOSIZE`
pub(crate) const IO_CAPACITY: usize = 1025;
/// `ARRAY_SIZE(opt_dip_algorithm_values)-1`
pub(crate) const DIFF_ALGORITHM_VALUES_COUNT: usize = 4;
/// `ARRAY_SIZE(opt_dip_inline_values)-1`
pub(crate) const DIFF_INLINE_VALUES_COUNT: usize = 4;
/// `kOptStatusline`
pub(crate) const STATUSLINE_INDEX: i32 = 294;
/// `sizeof(vimoption_T)`
pub(crate) const OPTION_SIZE: usize = 160;
/// `kOptCount`
pub(crate) const OPTION_COUNT: usize = 374;
/// `sizeof(winopt_T)`
pub(crate) const WINDOW_OPTIONS_SIZE: usize = 1640;
/// `offsetof(buf_T,b_p_wm)`
pub(crate) const BUFFER_WRAPMARGIN: usize = 10728;
/// `kOptWrap`
pub(crate) const WRAP_INDEX: i32 = 367;
/// `offsetof(win_T,w_p_diff)`
pub(crate) const WINDOW_DIFF: usize = 824;
/// `offsetof(win_T,w_grid_alloc.blending)`
pub(crate) const WINDOW_GRID_BLENDING: usize = 10378;
/// `offsetof(buf_T,b_p_vsts)`
pub(crate) const BUFFER_SOFT_TABSTOP_TEXT: usize = 10752;
/// `offsetof(buf_T,b_p_vts)`
pub(crate) const BUFFER_TABSTOP_TEXT: usize = 10776;
/// `offsetof(win_T,w_ns_hl)`
pub(crate) const WINDOW_HIGHLIGHT_NAMESPACE: usize = 24;
/// `offsetof(win_T,w_ns_hl_winhl)`
pub(crate) const WINDOW_WINHL_NAMESPACE: usize = 28;
/// `offsetof(win_T,w_hl_needs_update)`
pub(crate) const WINDOW_HIGHLIGHT_DIRTY: usize = 100;
/// `kOptLines`
pub(crate) const LINES_INDEX: i32 = 169;
/// `kOptColumns`
pub(crate) const COLUMNS_INDEX: i32 = 47;
/// `kOptPumblend`
pub(crate) const PUMBLEND_INDEX: i32 = 222;
/// `kOptScrolljump`
pub(crate) const SCROLLJUMP_INDEX: i32 = 246;
/// `kOptScroll`
pub(crate) const SCROLL_INDEX: i32 = 243;
/// `MIN_COLUMNS`
pub(crate) const MIN_COLUMNS: i32 = 12;
/// `K_ZERO`
pub(crate) const ZERO_KEY: i32 = -22783;
/// `offsetof(vimoption_T,fullname)`
pub(crate) const OPTION_NAME: usize = 0;
/// `offsetof(vimoption_T,opt_did_set_cb)`
pub(crate) const OPTION_SET_CALLBACK: usize = 96;
/// `offsetof(vimoption_T,script_ctx)`
pub(crate) const OPTION_CONTEXT: usize = 136;
/// `offsetof(vimoption_T,scope_idx)`
pub(crate) const OPTION_SCOPE_INDICES: usize = 48;
/// `offsetof(buf_T,b_p_syn)`
pub(crate) const BUFFER_SYNTAX_OPTION: usize = 10688;
/// `offsetof(buf_T,b_p_ft)`
pub(crate) const BUFFER_FILETYPE: usize = 10416;
/// `offsetof(buf_T,b_p_flp)`
pub(crate) const BUFFER_FORMATLIST: usize = 10432;
/// `offsetof(buf_T,b_flags)`
pub(crate) const BUFFER_FLAGS: usize = 140;
/// `offsetof(win_T,w_p_script_ctx)`
pub(crate) const WINDOW_SCRIPT_CONTEXTS: usize = 1224;
/// `offsetof(win_T,w_allbuf_opt.wo_script_ctx)`
pub(crate) const WINDOW_ALL_SCRIPT_CONTEXTS: usize = 2864;
/// `offsetof(win_T,w_p_wbr)`
pub(crate) const WINDOW_WINBAR: usize = 1088;
/// `BF_SYN_SET`
pub(crate) const SYN_SET_FLAG: i32 = 512;
/// `MAXCOL`
pub(crate) const MAX_COLUMN: i32 = 2147483647;
/// `EVENT_SYNTAX`
pub(crate) const SYNTAX_EVENT: i32 = 110;
/// `EVENT_OPTIONSET`
pub(crate) const OPTIONSET_EVENT: i32 = 85;
/// `VV_OPTION_TYPE`
pub(crate) const OPTION_TYPE_VAR: i32 = 67;
/// `VV_OPTION_OLD`
pub(crate) const OPTION_OLD_VAR: i32 = 63;
/// `VV_OPTION_NEW`
pub(crate) const OPTION_NEW_VAR: i32 = 62;
/// `VV_OPTION_COMMAND`
pub(crate) const OPTION_COMMAND_VAR: i32 = 66;
/// `VV_OPTION_OLDLOCAL`
pub(crate) const OPTION_OLD_LOCAL_VAR: i32 = 64;
/// `VV_OPTION_OLDGLOBAL`
pub(crate) const OPTION_OLD_GLOBAL_VAR: i32 = 65;
/// `ARRAY_SIZE(reovim_window_option_copy_fields)`
pub(crate) const WINDOW_COPY_COUNT: usize = 61;
/// `ARRAY_SIZE(reovim_window_option_string_fields)`
pub(crate) const WINDOW_STRING_COUNT: usize = 23;
/// `offsetof(winopt_T,wo_diff_saved)`
pub(crate) const WINDOW_OPTION_DIFF_SAVED: usize = 292;
/// `offsetof(buf_T,b_p_udf)`
pub(crate) const BUFFER_UNDO_FILE: usize = 10936;
/// `kOptWindow`
pub(crate) const WINDOW_INDEX: i32 = 358;
/// `STATUS_HEIGHT`
pub(crate) const STATUS_HEIGHT: i32 = 1;
/// `offsetof(vimoption_T,shortname)`
pub(crate) const OPTION_SHORTNAME: usize = 8;
/// `offsetof(vimoption_T,opt_expand_cb)`
pub(crate) const OPTION_EXPAND_CALLBACK: usize = 104;
/// `offsetof(expand_T,xp_line)`
pub(crate) const EXPAND_LINE: usize = 112;
/// `offsetof(expand_T,xp_shell)`
pub(crate) const EXPAND_SHELL: usize = 76;
/// `kOptWopFlagFuzzy`
pub(crate) const WILDOPTION_FUZZY: u32 = 1;
/// `sizeof(reovim_fuzzy_blocked_contexts)/sizeof(int)`
pub(crate) const FUZZY_BLOCKED_COUNT: usize = 25;
/// `offsetof(expand_T,xp_backslash)`
pub(crate) const EXPAND_BACKSLASH: usize = 72;
/// `offsetof(expand_T,xp_files)`
pub(crate) const EXPAND_FILES: usize = 104;
/// `offsetof(expand_T,xp_numfiles)`
pub(crate) const EXPAND_FILE_COUNT: usize = 80;
/// `offsetof(expand_T,xp_orig)`
pub(crate) const EXPAND_ORIGINAL: usize = 96;
/// `offsetof(win_T,w_p_arab)`
pub(crate) const ARABIC_WINDOW: usize = 808;
/// `kOptKeymap`
pub(crate) const KEYMAP_INDEX: i32 = 158;
/// `offsetof(buf_T,b_p_vsts_nopaste)`
pub(crate) const BUFFER_SOFT_TABSTOP_SAVED: usize = 10768;
/// `offsetof(CmdlineInfo,last_colors.colors)`
pub(crate) const CMDLINE_COLOR_VECTOR: usize = 120;
/// `MODE_CMDLINE`
pub(crate) const COMMAND_MODE: i32 = 8;
/// `offsetof(expand_T,xp_arg)`
pub(crate) const EXPAND_ARGUMENT: usize = 32;
/// `EXPAND_UNSUCCESSFUL`
pub(crate) const EXPAND_UNSUCCESSFUL: i32 = -2;
/// `offsetof(expand_T,xp_prefix)`
pub(crate) const EXPAND_PREFIX: usize = 24;
/// `offsetof(exarg_T,cmdidx)`
pub(crate) const EX_COMMAND_INDEX: usize = 64;
/// `CMD_setlocal`
pub(crate) const SETLOCAL_COMMAND: i32 = 402;
/// `CMD_setglobal`
pub(crate) const SETGLOBAL_COMMAND: i32 = 401;
/// `offsetof(expand_T,xp_selected)`
pub(crate) const EXPAND_SELECTED: usize = 88;
/// `offsetof(expand_T,xp_pattern_len)`
pub(crate) const EXPAND_PATTERN_LENGTH: usize = 16;
/// `offsetof(expand_T,xp_search_dir)`
pub(crate) const EXPAND_SEARCH_DIRECTION: usize = 376;
/// `offsetof(expand_T,xp_col)`
pub(crate) const EXPAND_COLUMN: usize = 84;
/// `K_KENTER`
pub(crate) const MENU_KEY_ENTER: i32 = -16715;
/// `CMD_bang`
pub(crate) const BANG_COMMAND: i32 = 548;
/// `CMD_terminal`
pub(crate) const TERMINAL_COMMAND: i32 = 471;
/// `sizeof(reovim_star_literal_contexts)/sizeof(int)`
pub(crate) const STAR_LITERAL_COUNT: usize = 12;
/// `offsetof(expand_T,xp_script_ctx)`
pub(crate) const EXPAND_SCRIPT_CONTEXT: usize = 48;
/// `EXPAND_FINDFUNC`
pub(crate) const COMPLETION_FIND_CONTEXT: i32 = 58;
/// `kOptWopFlagExacttext`
pub(crate) const COMPLETION_EXACT_TEXT: u32 = 8;
/// `offsetof(buf_T,b_ml.ml_line_count)`
pub(crate) const COMPLETION_LINE_COUNT: usize = 8;
/// `HLF_D`
pub(crate) const COMPLETION_DIRECTORY_HIGHLIGHT: i32 = 5;
/// `HLF_T`
pub(crate) const COMPLETION_TITLE_HIGHLIGHT: i32 = 23;
/// `offsetof(win_T,w_valid_cursor)`
pub(crate) const SEARCH_VALID_CURSOR: usize = 544;
/// `EXPAND_SIGN`
pub(crate) const COMPLETION_SIGN_TYPE: i32 = 34;
/// `offsetof(exarg_T,ea_getline)`
pub(crate) const SCRIPT_GETLINE: usize = 168;
/// `offsetof(exarg_T,skip)`
pub(crate) const SCRIPT_SKIP: usize = 72;
/// `REMAP_NONE`
pub(crate) const CMDLINE_REMAP_NONE: i32 = -1;
/// `offsetof(buf_T,b_p_ep)`
pub(crate) const BUFFER_EQUAL_PROGRAM: usize = 10832;
/// `offsetof(buf_T,b_p_ffu)`
pub(crate) const BUFFER_FIND_FUNCTION: usize = 10352;
/// `sizeof(((buf_T *)0)->b_p_script_ctx)`
pub(crate) const BUFFER_CONTEXT_BYTES: usize = 2208;
/// `offsetof(buf_T,b_p_bh)`
pub(crate) const BUFFER_HIDDEN: usize = 10144;
/// `offsetof(buf_T,b_p_script_ctx[kBufOptSwapfile])`
pub(crate) const BUFFER_SWAP_CONTEXT: usize = 9744;
/// `CMOD_NOSWAPFILE`
pub(crate) const BUFFER_NO_SWAP: i32 = 8192;
/// `offsetof(buf_T,b_p_ts)`
pub(crate) const BUFFER_TABSTOP_VALUE: usize = 10696;
/// `offsetof(buf_T,b_p_isk)`
pub(crate) const BUFFER_KEYWORD_OPTION: usize = 10448;
/// `K_WILD`
pub(crate) const COMMAND_WILD_KEY: i32 = -27901;
/// `EVENT_CURSORMOVEDC`
pub(crate) const COMMAND_CURSOR_EVENT: i32 = 40;
/// `EVENT_CMDLINECHANGED`
pub(crate) const COMMAND_CHANGED_EVENT: i32 = 25;
/// `HLF_E`
pub(crate) const COMMAND_ERROR_HIGHLIGHT: i32 = 6;
/// `EXPAND_COMMANDS`
pub(crate) const COMPLETION_COMMAND_CONTEXT: i32 = 1;
/// `offsetof(expand_T,xp_pre_incsearch_pos)`
pub(crate) const COMPLETION_PRESEARCH_OFFSET: usize = 380;
/// `offsetof(buf_T,handle)`
pub(crate) const CMDPREVIEW_BUFFER_HANDLE: usize = 0;
/// `offsetof(buf_T,b_p_tw)`
pub(crate) const CMDPREVIEW_TEXTWIDTH: usize = 10704;
/// `offsetof(win_T,w_p_fen)`
pub(crate) const CMDPREVIEW_FOLD_ENABLED: usize = 856;
/// `0x18`
pub(crate) const CMDPREVIEW_ENTER_FLAGS: i32 = 24;
/// `DOBUF_GOTO`
pub(crate) const CMDPREVIEW_GOTO_BUFFER: i32 = 0;
/// `DOBUF_FIRST`
pub(crate) const CMDPREVIEW_FIRST_BUFFER: i32 = 1;
/// `CMOD_NOSWAPFILE`
pub(crate) const CMDPREVIEW_NO_SWAP: i32 = 8192;
/// `offsetof(u_header_T,uh_next.ptr)`
pub(crate) const CMDPREVIEW_UNDO_NEXT: usize = 0;
/// `kOptInccommand`
pub(crate) const CMDPREVIEW_OPTION_INDEX: i32 = 144;
/// `EX_PREVIEW`
pub(crate) const CMDPREVIEW_PREVIEW_FLAG: u32 = 134217728;
/// `EX_RANGE`
pub(crate) const CMDPREVIEW_RANGE_FLAG: u32 = 1;
/// `sizeof(CmdlineInfo)`
pub(crate) const CMDLINE_STRUCTURE_SIZE: usize = 184;
/// `offsetof(ColoredCmdline,colors)`
pub(crate) const CMDLINE_COLORED_VECTOR: usize = 16;
/// `kExprFlagsDisallowEOC`
pub(crate) const CMDLINE_EXPRESSION_FLAGS: i32 = 2;
/// `offsetof(ColoredCmdline,prompt_id)`
pub(crate) const CMDLINE_COLOR_CACHE_PROMPT: usize = 0;
/// `offsetof(ColoredCmdline,cmdbuff)`
pub(crate) const CMDLINE_COLOR_CACHE_TEXT: usize = 8;
/// `offsetof(exarg_T,argt)`
pub(crate) const COMPLETION_EX_ARGUMENT_FLAGS: usize = 68;
/// `MB_MAXBYTES`
pub(crate) const COMPLETION_MAX_CHARACTER_BYTES: usize = 21;
/// `HLF_WM`
pub(crate) const COMPLETION_SELECTED_HIGHLIGHT: i32 = 27;
/// `offsetof(scriptitem_T,sn_name)`
pub(crate) const COMPLETION_SCRIPT_NAME_OFFSET: usize = 8;
/// `CMD_SIZE`
pub(crate) const COMPLETION_CONTEXT_RULE_COUNT: usize = crate::EX_COMMAND_COUNT as usize;
/// `kOptWopFlagTagfile`
pub(crate) const COMPLETION_TAGFILE_FLAG: u32 = 2;
/// `ABBR_OFF`
pub(crate) const CMDLINE_ABBREVIATION_OFFSET: i32 = 256;
/// `ARRAY_SIZE(reovim_cmdline_key_rules)`
pub(crate) const CMDLINE_KEY_RULE_COUNT: usize = 70;
/// `EVENT_CMDLINEENTER`
pub(crate) const CMDLINE_ENTER_EVENT: i32 = 26;
/// `EVENT_CMDLINELEAVE`
pub(crate) const CMDLINE_LEAVE_EVENT: i32 = 27;
/// `SID_NONE`
pub(crate) const CMDLINE_NO_SCRIPT_ID: i32 = -6;
/// `offsetof(win_T,w_p_culopt_flags)`
pub(crate) const WINDOW_CURSORLINE_FLAGS: usize = 4096;
/// `offsetof(buf_T,b_p_ff)`
pub(crate) const BUFFER_FORMAT: usize = 10408;
/// `offsetof(buf_T,b_p_bin)`
pub(crate) const BUFFER_BINARY: usize = 10136;
/// `offsetof(win_T,w_scbind_pos)`
pub(crate) const WINDOW_SCROLLBIND_POS: usize = 4120;
/// `SID_NONE`
pub(crate) const NO_SCRIPT_ID: i32 = -6;
/// `offsetof(expand_T,xp_pattern)`
pub(crate) const EXPAND_PATTERN: usize = 0;
/// `kOptFoldmethod`
pub(crate) const FOLDMETHOD_INDEX: i32 = 109;
/// `offsetof(expand_T,xp_context)`
pub(crate) const EXPAND_CONTEXT: usize = 8;
/// `offsetof(win_T,w_p_rl)`
pub(crate) const RIGHTLEFT_WINDOW: usize = 1008;
/// `offsetof(buf_T,b_ro_locked)`
pub(crate) const BUFFER_READ_LOCK: usize = 152;
/// `offsetof(exarg_T,forceit)`
pub(crate) const EX_FORCE: usize = 76;
/// `offsetof(exarg_T,cmd)`
pub(crate) const COMPLETION_EX_COMMAND: usize = 40;
/// `offsetof(buf_T,b_p_fenc)`
pub(crate) const BUFFER_ENCODING: usize = 10400;
