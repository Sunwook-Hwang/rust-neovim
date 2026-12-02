//! Compile-time values of the former `WindowHost` offset and scalar fields (Phase 3B Wave 2).
//! Each was filled with the literal below by the `reovim_window_host` initializer; the doc comment
//! names the C expression it equals (`tests/options_window_offset_const_verify.py`).

/// `offsetof(tabpage_T, tp_lastwin)`
pub const TAB_LAST: usize = 48;
/// `FR_ROW`
pub const FRAME_ROW: i32 = 1;
/// `offsetof(win_execute_T,wp)`
pub const EXEC_WIN: usize = 0;
/// `offsetof(win_execute_T,curpos)`
pub const EXEC_POS: usize = 8;
/// `offsetof(win_execute_T,cwd)`
pub const EXEC_CWD: usize = 20;
/// `offsetof(win_execute_T,cwd_status)`
pub const EXEC_STATUS: usize = 4116;
/// `offsetof(win_execute_T,apply_acd)`
pub const EXEC_ACD: usize = 4120;
/// `offsetof(win_execute_T,save_sfname)`
pub const EXEC_SFNAME: usize = 4128;
/// `offsetof(win_execute_T,switchwin)`
pub const EXEC_SWITCH: usize = 4136;
/// `sizeof(win_execute_T)`
pub const EXEC_SIZE: usize = 4160;
/// `offsetof(win_T,w_p_wfw)`
pub const WIN_FIXWIDTH: usize = 992;
/// `offsetof(win_T,w_fraction)`
pub const WIN_FRACTION: usize = 10904;
/// `offsetof(tabpage_T,tp_snapshot)`
pub const TAB_SNAPSHOT: usize = 168;
/// `sizeof(frame_T)`
pub const FRAME_SIZE: usize = 64;
/// `FRACTION_MULT`
pub const FRACTION_MULT: i32 = 16384;
/// `offsetof(win_T,w_pos_changed)`
pub const WIN_POS_CHANGED: usize = 10416;
/// `offsetof(win_T,w_config.relative)`
pub const WIN_RELATIVE: usize = 10468;
/// `offsetof(tabpage_T,tp_ch_used)`
pub const TAB_CH_USED: usize = 72;
/// `kFloatRelativeWindow`
pub const RELATIVE_WINDOW: i32 = 1;
/// `offsetof(win_T,w_prev_height)`
pub const WIN_PREV_HEIGHT: usize = 428;
/// `UPD_VALID`
pub const UPDATE_VALID: i32 = 10;
/// `UPD_SOME_VALID`
pub const UPDATE_SOME: i32 = 35;
/// `NOTDONE`
pub const NOTDONE: i32 = 2;
/// `offsetof(win_T,w_save_cursor.w_cursor_save)`
pub const WIN_SAVED_CURSOR: usize = 464;
/// `offsetof(win_T,w_save_cursor.w_cursor_corr)`
pub const WIN_CORRECTED_CURSOR: usize = 476;
/// `offsetof(win_T,w_save_cursor.w_topline_save)`
pub const WIN_SAVED_TOPLINE: usize = 456;
/// `offsetof(win_T,w_save_cursor.w_topline_corr)`
pub const WIN_CORRECTED_TOPLINE: usize = 460;
/// `kOptTclFlagUselast`
pub const TABCLOSE_USELAST: u32 = 2;
/// `kOptTclFlagLeft`
pub const TABCLOSE_LEFT: u32 = 1;
/// `offsetof(win_T,w_height_outer)`
pub const WIN_OUTER_HEIGHT: usize = 532;
/// `offsetof(win_T,w_width_outer)`
pub const WIN_OUTER_WIDTH: usize = 536;
/// `offsetof(win_T,w_last_topline)`
pub const WIN_LAST_TOPLINE: usize = 392;
/// `offsetof(win_T,w_last_topfill)`
pub const WIN_LAST_TOPFILL: usize = 396;
/// `offsetof(win_T,w_last_leftcol)`
pub const WIN_LAST_LEFTCOL: usize = 400;
/// `offsetof(win_T,w_last_skipcol)`
pub const WIN_LAST_SKIPCOL: usize = 404;
/// `offsetof(win_T,w_last_width)`
pub const WIN_LAST_WIDTH: usize = 408;
/// `offsetof(win_T,w_last_height)`
pub const WIN_LAST_HEIGHT: usize = 412;
/// `offsetof(win_T,w_prev_fraction_row)`
pub const WIN_PREV_FRACTION_ROW: usize = 10908;
/// `offsetof(win_T,w_p_script_ctx[kWinOptScroll].sc_sid)`
pub const WIN_SCROLL_SID: usize = 2016;
/// `offsetof(win_T,w_p_script_ctx[kWinOptScroll].sc_lnum)`
pub const WIN_SCROLL_LNUM: usize = 2024;
/// `SID_WINLAYOUT`
pub const LAYOUT_SID: i32 = -7;
/// `offsetof(win_T,w_do_win_fix_cursor)`
pub const WIN_FIX_CURSOR_PENDING: usize = 488;
/// `offsetof(win_T,w_prev_winrow)`
pub const WIN_PREV_ROW: usize = 424;
/// `VALID_WCOL`
pub const VALID_WCOL: i32 = 2;
/// `VALID_CROW`
pub const VALID_CROW: i32 = 16;
/// `MODE_NORMAL|MODE_CMDLINE|MODE_TERMINAL`
pub const NORMAL_MODES: i32 = 137;
/// `offsetof(win_T,w_config.external)`
pub const WIN_EXTERNAL: usize = 10472;
/// `MODE_INSERT`
pub const INSERT_MODE: i32 = 16;
/// `offsetof(tabpage_T,tp_old_Rows_avail)`
pub const TAB_OLD_ROWS: usize = 56;
/// `offsetof(tabpage_T,tp_old_Columns)`
pub const TAB_OLD_COLUMNS: usize = 64;
/// `WEE_CURWIN_INVALID`
pub const ENTER_INVALID: i32 = 2;
/// `EVENT_BUFLEAVE`
pub const EVENT_BUFLEAVE: i32 = 7;
/// `EVENT_WINLEAVE`
pub const EVENT_WINLEAVE: i32 = 140;
/// `EVENT_TABLEAVE`
pub const EVENT_TABLEAVE: i32 = 114;
/// `EVENT_TABENTER`
pub const EVENT_TABENTER: i32 = 113;
/// `EVENT_BUFENTER`
pub const EVENT_BUFENTER: i32 = 3;
/// `offsetof(win_T,w_pcmark)`
pub const WIN_PCMARK: usize = 4160;
/// `offsetof(win_T,w_prev_pcmark)`
pub const WIN_PREV_PCMARK: usize = 4172;
/// `offsetof(win_T,w_s)`
pub const WIN_SYNTAX: usize = 16;
/// `offsetof(buf_T,b_s)`
pub const BUF_SYNTAX: usize = 11264;
/// `offsetof(alist_T,al_refcount)`
pub const ALIST_REFS: usize = 24;
/// `offsetof(tabpage_T,tp_prevdir)`
pub const TAB_PREVDIR: usize = 232;
/// `offsetof(WinInfo,wi_optset)`
pub const INFO_OPTSET: usize = 48;
/// `offsetof(WinInfo,wi_opt)`
pub const INFO_OPTIONS: usize = 56;
/// `offsetof(WinInfo,wi_folds)`
pub const INFO_FOLDS: usize = 1704;
/// `sizeof(((win_T *)0)->w_grid_alloc)`
pub const GRID_SIZE: usize = 96;
/// `SNAP_COUNT`
pub const SNAPSHOT_COUNT: i32 = 3;
/// `offsetof(win_T,w_p_cc)`
pub const WIN_COLORCOLUMN: usize = 1056;
/// `offsetof(win_T,w_p_cc_cols)`
pub const WIN_COLORCOLUMNS: usize = 4088;
/// `offsetof(buf_T,b_p_tw)`
pub const BUF_TEXTWIDTH: usize = 10704;
/// `offsetof(win_T,w_grid_alloc.pending_comp_index_update)`
pub const GRID_PENDING: usize = 10409;
/// `offsetof(win_T,w_grid_alloc.chars)`
pub const GRID_CHARS: usize = 10328;
/// `WSP_ABOVE`
pub const SPLIT_ABOVE: i32 = 128;
/// `WSP_TOP`
pub const SPLIT_TOP: i32 = 8;
/// `WSP_BOT`
pub const SPLIT_BOTTOM: i32 = 16;
/// `WSP_HELP`
pub const SPLIT_HELP: i32 = 32;
/// `WSP_QUICKFIX`
pub const SPLIT_QUICKFIX: i32 = 1024;
/// `SNAP_HELP_IDX`
pub const SNAPSHOT_HELP: i32 = 0;
/// `SNAP_QUICKFIX_IDX`
pub const SNAPSHOT_QUICKFIX: i32 = 2;
/// `offsetof(win_T,w_prevdir)`
pub const WIN_PREVDIR: usize = 800;
/// `offsetof(win_T,w_alt_fnum)`
pub const WIN_ALT_FNUM: usize = 768;
/// `offsetof(win_T,w_tagstack)`
pub const WIN_TAGSTACK: usize = 9016;
/// `offsetof(win_T,w_tagstacklen)`
pub const WIN_TAGSTACK_LEN: usize = 10300;
/// `offsetof(win_T,w_tagstackidx)`
pub const WIN_TAGSTACK_INDEX: usize = 10296;
/// `offsetof(win_T,w_changelistidx)`
pub const WIN_CHANGELIST_INDEX: usize = 8992;
/// `offsetof(taggy_T,tagname)`
pub const TAG_NAME: usize = 0;
/// `offsetof(taggy_T,user_data)`
pub const TAG_USER_DATA: usize = 56;
/// `sizeof(taggy_T)`
pub const TAG_SIZE: usize = 64;
/// `WSP_NEWLOC`
pub const SPLIT_NEWLOC: i32 = 256;
/// `offsetof(buf_T,b_locked_split)`
pub const BUFFER_SPLIT_LOCK: usize = 148;
/// `CMD_tabnew`
pub const COMMAND_TABNEW: i32 = 462;
/// `kErrorTypeNone`
pub const ERROR_NONE: i32 = -1;
/// `offsetof(frame_T,fr_newheight)`
pub const FRAME_NEW_HEIGHT: usize = 16;
/// `offsetof(frame_T,fr_newwidth)`
pub const FRAME_NEW_WIDTH: usize = 8;
/// `EVENT_TABCLOSEDPRE`
pub const EVENT_TABCLOSEDPRE: i32 = 112;
/// `EVENT_WINCLOSED`
pub const EVENT_WINCLOSED: i32 = 138;
/// `EVENT_WINNEWPRE`
pub const EVENT_WINNEWPRE: i32 = 142;
/// `Ctrl_C`
pub const CTRL_C: i32 = 3;
/// `EVENT_TABNEWENTERED`
pub const EVENT_TABNEWENTERED: i32 = 116;
/// `EVENT_WINENTER`
pub const EVENT_WINENTER: i32 = 139;
/// `sizeof(aucmdwin_T)`
pub const AUCMD_SIZE: usize = 16;
/// `offsetof(aucmdwin_T,auc_win)`
pub const AUCMD_WINDOW: usize = 0;
/// `offsetof(WinConfig,title_chunks)`
pub const CONFIG_TITLE: usize = 400;
/// `offsetof(WinConfig,footer_chunks)`
pub const CONFIG_FOOTER: usize = 440;
/// `offsetof(WinConfig,style)`
pub const CONFIG_STYLE: usize = 60;
/// `offsetof(VirtText,items)`
pub const TEXT_ITEMS: usize = 16;
/// `offsetof(win_T,w_grid_alloc.mouse_enabled)`
pub const GRID_MOUSE: usize = 10379;
/// `offsetof(win_T,w_viewport_last_topline)`
pub const WIN_VIEWPORT_TOPLINE: usize = 568;
/// `offsetof(win_T,w_allbuf_opt.wo_so)`
pub const WIN_ALL_SCROLLOFF: usize = 2800;
/// `offsetof(win_T,w_p_siso)`
pub const WIN_SIDESCROLLOFF: usize = 1152;
/// `offsetof(win_T,w_allbuf_opt.wo_siso)`
pub const WIN_ALL_SIDESCROLLOFF: usize = 2792;
/// `offsetof(win_T,w_next_match_id)`
pub const WIN_NEXT_MATCH_ID: usize = 9008;
/// `sizeof(tabpage_T)`
pub const TAB_SIZE: usize = 240;
/// `sizeof(win_T)`
pub const WIN_SIZE: usize = 10992;
/// `offsetof(win_T,w_allbuf_opt)`
pub const WIN_ALLBUF_OPTIONS: usize = 2448;
/// `offsetof(win_T,w_p_lcs_chars.multispace)`
pub const WIN_MULTISPACE: usize = 256;
/// `offsetof(win_T,w_p_lcs_chars.leadmultispace)`
pub const WIN_LEADMULTISPACE: usize = 264;
/// `offsetof(WinInfo,wi_win)`
pub const INFO_WINDOW: usize = 0;
/// `kWinStyleMinimal`
pub const MINIMAL_STYLE: i32 = 1;
/// `0x04`
pub const ENTER_NEW: i32 = 4;
/// `EVENT_TABNEW`
pub const EVENT_TABNEW: i32 = 115;
/// `offsetof(win_T,w_hl_attr_normal)`
pub const WIN_NORMAL_ATTR: usize = 92;
/// `offsetof(win_T,w_hl_attr_normalnc)`
pub const WIN_NORMALNC_ATTR: usize = 96;
/// `CMOD_CONFIRM`
pub const CONFIRM_FLAG: i32 = 128;
/// `offsetof(WinConfig,focusable)`
pub const CONFIG_FOCUSABLE: usize = 49;
/// `offsetof(win_T,w_viewport_last_botline)`
pub const WIN_VIEWPORT_BOTLINE: usize = 572;
/// `offsetof(win_T,w_viewport_last_topfill)`
pub const WIN_VIEWPORT_TOPFILL: usize = 576;
/// `offsetof(win_T,w_viewport_last_skipcol)`
pub const WIN_VIEWPORT_SKIPCOL: usize = 580;
/// `EVENT_WINRESIZED`
pub const EVENT_WINRESIZED: i32 = 143;
/// `EVENT_WINSCROLLED`
pub const EVENT_WINSCROLLED: i32 = 144;
/// `offsetof(tabpage_T,tp_did_tabclosedpre)`
pub const TAB_CLOSED_PRE: usize = 80;
/// `CMD_close`
pub const COMMAND_CLOSE: i32 = 79;
/// `DOBUF_UNLOAD`
pub const UNLOAD_BUFFER: i32 = 2;
/// `EVENT_TABCLOSED`
pub const EVENT_TABCLOSED: i32 = 111;
/// `offsetof(WinConfig,window)`
pub const CONFIG_WINDOW: usize = 0;
/// `offsetof(WinConfig,bufpos)`
pub const CONFIG_BUFPOS: usize = 4;
/// `offsetof(WinConfig,fixed)`
pub const CONFIG_FIXED: usize = 469;
/// `offsetof(WinConfig,external)`
pub const CONFIG_EXTERNAL: usize = 48;
/// `offsetof(WinConfig,relative)`
pub const CONFIG_RELATIVE: usize = 44;
/// `offsetof(WinConfig,zindex)`
pub const CONFIG_ZINDEX: usize = 56;
/// `offsetof(ScreenGrid,comp_row)`
pub const GRID_COMP_ROW: usize = 64;
/// `offsetof(ScreenGrid,comp_col)`
pub const GRID_COMP_COL: usize = 68;
/// `offsetof(ScreenGrid,comp_index)`
pub const GRID_COMP_INDEX: usize = 80;
/// `offsetof(ScreenGrid,zindex)`
pub const GRID_ZINDEX: usize = 60;
/// `offsetof(ScreenGrid,valid)`
pub const GRID_VALID: usize = 56;
/// `kFloatRelativeLaststatus`
pub const RELATIVE_LASTSTATUS: i32 = 5;
/// `kFloatRelativeTabline`
pub const RELATIVE_TABLINE: i32 = 4;
/// `kFloatAnchorEast`
pub const ANCHOR_EAST: i32 = 1;
/// `kFloatAnchorSouth`
pub const ANCHOR_SOUTH: i32 = 2;
/// `kZIndexMessages`
pub const MESSAGES_ZINDEX: i32 = 200;
/// `WSP_ROOM`
pub const SPLIT_ROOM: i32 = 1;
/// `WSP_BELOW`
pub const SPLIT_BELOW_FLAG: i32 = 64;
/// `WSP_NOENTER`
pub const SPLIT_NOENTER: i32 = 512;
/// `WSP_HOR`
pub const SPLIT_HORIZONTAL: i32 = 4;
/// `K_DOWN`
pub const KEY_DOWN: i32 = -25707;
/// `K_UP`
pub const KEY_UP: i32 = -30059;
/// `K_LEFT`
pub const KEY_LEFT: i32 = -27755;
/// `K_RIGHT`
pub const KEY_RIGHT: i32 = -29291;
/// `K_BS`
pub const KEY_BACKSPACE: i32 = -25195;
/// `K_KENTER`
pub const KEY_ENTER: i32 = -16715;
/// `offsetof(ScreenGrid,handle)`
pub const SCREEN_HANDLE: usize = 0;
/// `offsetof(ScreenGrid,chars)`
pub const SCREEN_CHARS: usize = 8;
/// `offsetof(ScreenGrid,mouse_enabled)`
pub const SCREEN_MOUSE: usize = 59;
/// `offsetof(win_T,w_p_spell)`
pub const WIN_SPELL: usize = 1036;
/// `offsetof(win_T,w_p_fcs)`
pub const WIN_FILLCHARS: usize = 1184;
/// `offsetof(win_T,w_p_winhl)`
pub const WIN_HIGHLIGHTS: usize = 1168;
/// `offsetof(win_T,w_p_scl)`
pub const WIN_SIGNCOLUMN: usize = 1144;
/// `offsetof(win_T,w_hl_needs_update)`
pub const WIN_HIGHLIGHT_UPDATE: usize = 100;
/// `offsetof(WinConfig,noautocmd)`
pub const CONFIG_NOAUTOCMD: usize = 468;
/// `sizeof(((WinConfig *)0)->border_hl_ids)`
pub const CONFIG_BORDER_HL_SIZE: usize = 32;
/// `kFloatRelativeCursor`
pub const RELATIVE_CURSOR: i32 = 2;
/// `kFloatRelativeMouse`
pub const RELATIVE_MOUSE: i32 = 3;
/// `kFloatRelativeEditor`
pub const RELATIVE_EDITOR: i32 = 0;
/// `offsetof(buf_T,b_prev)`
pub const BUFFER_PREV: usize = 128;
/// `offsetof(WinInfo,wi_opt.wo_diff)`
pub const INFO_DIFF: usize = 72;
/// `offsetof(WinInfo,wi_mark)`
pub const INFO_MARK: usize = 8;
/// `CMOD_HIDE`
pub const HIDE_FLAG: i32 = 32;
/// `kOptJopFlagView`
pub const JUMP_VIEW: u32 = 2;
/// `offsetof(buf_T,b_p_bt)`
pub const BUFFER_BUFTYPE: usize = 10152;
/// `offsetof(WinInfo,wi_fold_manual)`
pub const INFO_MANUAL: usize = 1696;
/// `offsetof(WinInfo,wi_changelistidx)`
pub const INFO_CHANGE: usize = 1728;
/// `offsetof(win_T,w_fold_manual)`
pub const WINDOW_MANUAL: usize = 664;
/// `offsetof(win_T,w_foldinvalid)`
pub const WINDOW_FOLDINVALID: usize = 665;
/// `offsetof(win_T,w_folds)`
pub const WINDOW_FOLDS: usize = 640;
/// `sizeof(WinInfo)`
pub const INFO_SIZE: usize = 1736;
/// `EVENT_BUFADD`
pub const EVENT_BUFADD: i32 = 0;
/// `EVENT_BUFDELETE`
pub const EVENT_BUFDELETE: i32 = 2;
/// `offsetof(buf_T,file_id)`
pub const BUFFER_FILE_ID: usize = 192;
/// `offsetof(buf_T,file_id_valid)`
pub const BUFFER_FILE_ID_VALID: usize = 184;
/// `offsetof(buf_T,b_p_fixeol)`
pub const BUFFER_FIXEOL: usize = 10384;
/// `EVENT_BUFFILEPRE`
pub const EVENT_FILEPRE: i32 = 5;
/// `EVENT_BUFFILEPOST`
pub const EVENT_FILEPOST: i32 = 4;
/// `offsetof(buf_T,changedtick_di.di_key)`
pub const BUFFER_TICK_KEY: usize = 233;
/// `offsetof(buf_T,b_p_fenc)`
pub const CLEANUP_B_P_FENC: usize = 10400;
/// `offsetof(buf_T,b_p_ff)`
pub const CLEANUP_B_P_FF: usize = 10408;
/// `offsetof(buf_T,b_p_bh)`
pub const CLEANUP_B_P_BH: usize = 10144;
/// `offsetof(buf_T,b_p_def)`
pub const CLEANUP_B_P_DEF: usize = 10456;
/// `offsetof(buf_T,b_p_inc)`
pub const CLEANUP_B_P_INC: usize = 10464;
/// `offsetof(buf_T,b_p_inex)`
pub const CLEANUP_B_P_INEX: usize = 10472;
/// `offsetof(buf_T,b_p_inde)`
pub const CLEANUP_B_P_INDE: usize = 10488;
/// `offsetof(buf_T,b_p_indk)`
pub const CLEANUP_B_P_INDK: usize = 10504;
/// `offsetof(buf_T,b_p_fp)`
pub const CLEANUP_B_P_FP: usize = 10512;
/// `offsetof(buf_T,b_p_fex)`
pub const CLEANUP_B_P_FEX: usize = 10520;
/// `offsetof(buf_T,b_p_kp)`
pub const CLEANUP_B_P_KP: usize = 10536;
/// `offsetof(buf_T,b_p_mps)`
pub const CLEANUP_B_P_MPS: usize = 10568;
/// `offsetof(buf_T,b_p_fo)`
pub const CLEANUP_B_P_FO: usize = 10424;
/// `offsetof(buf_T,b_p_flp)`
pub const CLEANUP_B_P_FLP: usize = 10432;
/// `offsetof(buf_T,b_p_isk)`
pub const CLEANUP_B_P_ISK: usize = 10448;
/// `offsetof(buf_T,b_p_vsts)`
pub const CLEANUP_B_P_VSTS: usize = 10752;
/// `offsetof(buf_T,b_p_vsts_nopaste)`
pub const CLEANUP_B_P_VSTS_NOPASTE: usize = 10768;
/// `offsetof(buf_T,b_p_vsts_array)`
pub const CLEANUP_B_P_VSTS_ARRAY: usize = 10760;
/// `offsetof(buf_T,b_p_vts)`
pub const CLEANUP_B_P_VTS: usize = 10776;
/// `offsetof(buf_T,b_p_vts_array)`
pub const CLEANUP_B_P_VTS_ARRAY: usize = 10784;
/// `offsetof(buf_T,b_p_keymap)`
pub const CLEANUP_B_P_KEYMAP: usize = 10792;
/// `offsetof(buf_T,b_kmap_ga)`
pub const CLEANUP_B_KMAP_GA: usize = 7864;
/// `offsetof(buf_T,b_p_com)`
pub const CLEANUP_B_P_COM: usize = 10224;
/// `offsetof(buf_T,b_p_cms)`
pub const CLEANUP_B_P_CMS: usize = 10232;
/// `offsetof(buf_T,b_p_nf)`
pub const CLEANUP_B_P_NF: usize = 10592;
/// `offsetof(buf_T,b_p_syn)`
pub const CLEANUP_B_P_SYN: usize = 10688;
/// `offsetof(buf_T,b_s.b_syn_isk)`
pub const CLEANUP_B_S_B_SYN_ISK: usize = 12424;
/// `offsetof(buf_T,b_s.b_p_spc)`
pub const CLEANUP_B_S_B_P_SPC: usize = 12344;
/// `offsetof(buf_T,b_s.b_p_spf)`
pub const CLEANUP_B_S_B_P_SPF: usize = 12360;
/// `offsetof(buf_T,b_s.b_cap_prog)`
pub const CLEANUP_B_S_B_CAP_PROG: usize = 12352;
/// `offsetof(buf_T,b_s.b_p_spl)`
pub const CLEANUP_B_S_B_P_SPL: usize = 12368;
/// `offsetof(buf_T,b_s.b_p_spo)`
pub const CLEANUP_B_S_B_P_SPO: usize = 12376;
/// `offsetof(buf_T,b_p_ft)`
pub const CLEANUP_B_P_FT: usize = 10416;
/// `offsetof(buf_T,b_p_cink)`
pub const CLEANUP_B_P_CINK: usize = 10200;
/// `offsetof(buf_T,b_p_cino)`
pub const CLEANUP_B_P_CINO: usize = 10192;
/// `offsetof(buf_T,b_p_lop)`
pub const CLEANUP_B_P_LOP: usize = 10552;
/// `offsetof(buf_T,b_p_cinsd)`
pub const CLEANUP_B_P_CINSD: usize = 10216;
/// `offsetof(buf_T,b_p_cinw)`
pub const CLEANUP_B_P_CINW: usize = 10208;
/// `offsetof(buf_T,b_p_cot)`
pub const CLEANUP_B_P_COT: usize = 10240;
/// `offsetof(buf_T,b_p_cpt)`
pub const CLEANUP_B_P_CPT: usize = 10256;
/// `offsetof(buf_T,b_p_cfu)`
pub const CLEANUP_B_P_CFU: usize = 10280;
/// `offsetof(buf_T,b_cfu_cb)`
pub const CLEANUP_B_CFU_CB: usize = 10288;
/// `offsetof(buf_T,b_p_ofu)`
pub const CLEANUP_B_P_OFU: usize = 10304;
/// `offsetof(buf_T,b_ofu_cb)`
pub const CLEANUP_B_OFU_CB: usize = 10312;
/// `offsetof(buf_T,b_p_tsrfu)`
pub const CLEANUP_B_P_TSRFU: usize = 10904;
/// `offsetof(buf_T,b_tsrfu_cb)`
pub const CLEANUP_B_TSRFU_CB: usize = 10912;
/// `offsetof(buf_T,b_p_cpt_cb)`
pub const CLEANUP_B_P_CPT_CB: usize = 10264;
/// `offsetof(buf_T,b_p_cpt_count)`
pub const CLEANUP_B_P_CPT_COUNT: usize = 10272;
/// `offsetof(buf_T,b_p_gefm)`
pub const CLEANUP_B_P_GEFM: usize = 10800;
/// `offsetof(buf_T,b_p_gp)`
pub const CLEANUP_B_P_GP: usize = 10808;
/// `offsetof(buf_T,b_p_mp)`
pub const CLEANUP_B_P_MP: usize = 10816;
/// `offsetof(buf_T,b_p_efm)`
pub const CLEANUP_B_P_EFM: usize = 10824;
/// `offsetof(buf_T,b_p_ep)`
pub const CLEANUP_B_P_EP: usize = 10832;
/// `offsetof(buf_T,b_p_path)`
pub const CLEANUP_B_P_PATH: usize = 10840;
/// `offsetof(buf_T,b_p_tags)`
pub const CLEANUP_B_P_TAGS: usize = 10856;
/// `offsetof(buf_T,b_p_tc)`
pub const CLEANUP_B_P_TC: usize = 10864;
/// `offsetof(buf_T,b_p_tfu)`
pub const CLEANUP_B_P_TFU: usize = 10328;
/// `offsetof(buf_T,b_tfu_cb)`
pub const CLEANUP_B_TFU_CB: usize = 10336;
/// `offsetof(buf_T,b_p_ffu)`
pub const CLEANUP_B_P_FFU: usize = 10352;
/// `offsetof(buf_T,b_ffu_cb)`
pub const CLEANUP_B_FFU_CB: usize = 10360;
/// `offsetof(buf_T,b_p_dict)`
pub const CLEANUP_B_P_DICT: usize = 10880;
/// `offsetof(buf_T,b_p_dia)`
pub const CLEANUP_B_P_DIA: usize = 10888;
/// `offsetof(buf_T,b_p_tsr)`
pub const CLEANUP_B_P_TSR: usize = 10896;
/// `offsetof(buf_T,b_p_qe)`
pub const CLEANUP_B_P_QE: usize = 10608;
/// `offsetof(buf_T,b_p_ac)`
pub const CLEANUP_B_P_AC: usize = 10104;
/// `offsetof(buf_T,b_p_fs)`
pub const CLEANUP_B_P_FS: usize = 10532;
/// `offsetof(buf_T,b_p_ul)`
pub const CLEANUP_B_P_UL: usize = 10928;
/// `offsetof(buf_T,b_p_lw)`
pub const CLEANUP_B_P_LW: usize = 10944;
/// `offsetof(buf_T,b_p_bkc)`
pub const CLEANUP_B_P_BKC: usize = 10120;
/// `offsetof(buf_T,b_p_menc)`
pub const CLEANUP_B_P_MENC: usize = 10560;
/// `offsetof(buf_T,b_s.b_langp)`
pub const BUFFER_LANGUAGES: usize = 12056;
/// `offsetof(buf_T,b_ucmds)`
pub const BUFFER_USER_COMMANDS: usize = 7680;
/// `offsetof(buf_T,b_p_channel)`
pub const BUFFER_CHANNEL: usize = 10176;
/// `DOBUF_WIPE`
pub const WIPE_ACTION: i32 = 4;
/// `offsetof(buf_T,b_p_ml)`
pub const BUFFER_MODELINE: usize = 10576;
/// `offsetof(sctx_T,sc_sid)`
pub const CONTEXT_ID: usize = 0;
/// `offsetof(sctx_T,sc_seq)`
pub const CONTEXT_SEQUENCE: usize = 4;
/// `offsetof(sctx_T,sc_lnum)`
pub const CONTEXT_LINE: usize = 8;
/// `SID_MODELINE`
pub const MODELINE_SID: i32 = -1;
/// `OPT_MODELINE|OPT_LOCAL`
pub const MODELINE_SET_FLAGS: i32 = 6;
/// `NODE_OTHER`
pub const NODE_OTHER: i32 = 2;
/// `NODE_WRITABLE`
pub const NODE_WRITABLE: i32 = 1;
/// `offsetof(regmatch_T,regprog)`
pub const MATCH_PROGRAM: usize = 0;
/// `offsetof(regmatch_T,rm_ic)`
pub const MATCH_IGNORE_CASE: usize = 172;
/// `GETF_ALT`
pub const GETFILE_ALT: i32 = 2;
/// `GETF_SWITCH`
pub const GETFILE_SWITCH: i32 = 4;
/// `GETF_SETMARK`
pub const GETFILE_SETMARK: i32 = 1;
/// `kOptSwbFlagSplit`
pub const SWITCHBUF_SPLIT: u32 = 4;
/// `EVENT_BUFUNLOAD`
pub const EVENT_BUFUNLOAD: i32 = 15;
/// `EVENT_BUFWIPEOUT`
pub const EVENT_BUFWIPEOUT: i32 = 18;
/// `BF_READERR`
pub const READ_ERROR_FLAG: i32 = 64;
/// `offsetof(buf_T,b_prompt_text)`
pub const BUFFER_PROMPT_TEXT: usize = 11176;
/// `offsetof(buf_T,b_prompt_callback)`
pub const BUFFER_PROMPT_CALLBACK: usize = 11184;
/// `offsetof(buf_T,b_prompt_interrupt)`
pub const BUFFER_PROMPT_INTERRUPT: usize = 11200;
/// `offsetof(buf_T,b_last_insert)`
pub const BUFFER_LAST_INSERT: usize = 1504;
/// `offsetof(buf_T,b_last_change)`
pub const BUFFER_LAST_CHANGE: usize = 1544;
/// `offsetof(buf_T,b_prompt_start)`
pub const BUFFER_PROMPT_START: usize = 11224;
/// `offsetof(buf_T,b_namedm)`
pub const BUFFER_NAMED_MARKS: usize = 384;
/// `offsetof(buf_T,b_wininfo.capacity)`
pub const BUFFER_INFOS_CAPACITY: usize = 296;
/// `sizeof(fmark_T)`
pub const FMARK_SIZE: usize = 40;
/// `offsetof(fmark_T,additional_data)`
pub const FMARK_ADDITIONAL: usize = 32;
/// `NMARKS`
pub const NAMED_MARKS_COUNT: usize = 26;
/// `sizeof(((buf_T *)0)->b_changelist)`
pub const CHANGE_MARKS_BYTES: usize = 4000;
/// `DO_NOT_FREE_CNT`
pub const DICT_KEEP_THRESHOLD: i32 = 1073741823;
/// `CMOD_KEEPALT`
pub const KEEP_ALT_FLAG: i32 = 256;
/// `offsetof(alist_T,al_ga.ga_len)`
pub const ARGUMENT_COUNT: usize = 0;
/// `offsetof(win_T,w_arg_idx_invalid)`
pub const ARGUMENT_INVALID: usize = 788;
/// `offsetof(buf_T,b_did_filetype)`
pub const BUFFER_DID_FILETYPE: usize = 7742;
/// `offsetof(buf_T,b_kmap_state)`
pub const BUFFER_KEYMAP_STATE: usize = 7856;
/// `offsetof(win_T,w_topline_was_set)`
pub const WINDOW_TOPLINE_WAS_SET: usize = 368;
/// `offsetof(synblock_T,b_p_spl)`
pub const SYNTAX_SPELL_LANGUAGE: usize = 1104;
/// `EVENT_BUFWINENTER`
pub const EVENT_BUFWINENTER: i32 = 16;
/// `DOBUF_DEL`
pub const DELETE_BUFFER_ACTION: i32 = 3;
/// `DOBUF_GOTO`
pub const GOTO_BUFFER_ACTION: i32 = 0;
/// `SEA_NONE`
pub const SWAP_NONE: i32 = 0;
/// `SEA_RECOVER`
pub const SWAP_RECOVER: i32 = 3;
/// `SEA_DIALOG`
pub const SWAP_DIALOG: i32 = 1;
/// `BLN_CURBUF|BLN_LISTED`
pub const CURRENT_LISTED_FLAGS: i32 = 3;
/// `offsetof(exarg_T,cmdidx)`
pub const EX_COMMAND_ID: usize = 64;
/// `offsetof(exarg_T,cmd)`
pub const EX_COMMAND_NAME: usize = 40;
/// `offsetof(exarg_T,forceit)`
pub const EX_COMMAND_FORCE: usize = 76;
/// `DOBUF_SPLIT`
pub const SPLIT_BUFFER_ACTION: i32 = 1;
/// `DOBUF_SKIPHELP`
pub const SKIP_HELP_FLAG: i32 = 4;
/// `DOBUF_CURRENT`
pub const BUFFER_CURRENT_START: i32 = 0;
/// `DOBUF_FIRST`
pub const BUFFER_FIRST_START: i32 = 1;
/// `FORWARD`
pub const BUFFER_FORWARD: i32 = 1;
/// `DOBUF_UNLOAD`
pub const UNLOAD_BUFFER_ACTION: i32 = 2;
/// `offsetof(buf_T,b_last_changedtick_pum)`
pub const BUFFER_LAST_POPUP_TICK: usize = 264;
/// `offsetof(memfile_T,mf_dirty)`
pub const MEMFILE_DIRTY: usize = 172;
/// `BF_NEVERLOADED`
pub const BUFFER_NEVERLOADED_FLAG: i32 = 4;
/// `VALID_TOPLINE`
pub const BUFFER_VALID_TOPLINE: i32 = 128;
/// `READ_NEW`
pub const BUFFER_READ_NEW: i32 = 1;
/// `READ_FIFO`
pub const BUFFER_READ_FIFO: i32 = 64;
/// `READ_STDIN`
pub const BUFFER_READ_STDIN: i32 = 4;
/// `READ_NOWINENTER`
pub const BUFFER_READ_NOWINENTER: i32 = 128;
/// `BF_WRITE_MASK`
pub const BUFFER_WRITE_MASK: i32 = 88;
/// `EVENT_FILEAPPENDCMD`
pub const EVENT_FILEAPPENDCMD: i32 = 48;
/// `EVENT_FILEAPPENDPRE`
pub const EVENT_FILEAPPENDPRE: i32 = 50;
/// `EVENT_FILTERWRITEPRE`
pub const EVENT_FILTERWRITEPRE: i32 = 65;
/// `EVENT_BUFWRITECMD`
pub const EVENT_BUFWRITECMD: i32 = 20;
/// `EVENT_BUFWRITEPRE`
pub const EVENT_BUFWRITEPRE: i32 = 22;
/// `EVENT_FILEWRITECMD`
pub const EVENT_FILEWRITECMD: i32 = 59;
/// `EVENT_FILEWRITEPRE`
pub const EVENT_FILEWRITEPRE: i32 = 61;
/// `EVENT_FILEAPPENDPOST`
pub const EVENT_FILEAPPENDPOST: i32 = 49;
/// `EVENT_FILTERWRITEPOST`
pub const EVENT_FILTERWRITEPOST: i32 = 64;
/// `EVENT_BUFWRITEPOST`
pub const EVENT_BUFWRITEPOST: i32 = 21;
/// `EVENT_FILEWRITEPOST`
pub const EVENT_FILEWRITEPOST: i32 = 60;
/// `offsetof(buf_T,b_bufvar)`
pub const BUFFER_SCOPE_VARIABLE: usize = 11136;
/// `offsetof(buf_T,b_u_synced)`
pub const BUFFER_UNDO_SYNCED: usize = 7780;
/// `offsetof(buf_T,b_s.b_keywtab)`
pub const BUFFER_KEYWORDS: usize = 11264;
/// `offsetof(buf_T,b_s.b_keywtab_ic)`
pub const BUFFER_KEYWORDS_IGNORE_CASE: usize = 11560;
/// `offsetof(buf_T,b_prompt_append_new_line)`
pub const BUFFER_PROMPT_APPEND: usize = 11216;
/// `offsetof(buf_T,update_channels.items)`
pub const BUFFER_UPDATE_CHANNELS_ITEMS: usize = 12672;
/// `offsetof(buf_T,update_channels.size)`
pub const BUFFER_UPDATE_CHANNELS_SIZE: usize = 12656;
/// `offsetof(buf_T,update_channels.capacity)`
pub const BUFFER_UPDATE_CHANNELS_CAPACITY: usize = 12664;
/// `offsetof(buf_T,update_callbacks.items)`
pub const BUFFER_UPDATE_CALLBACKS_ITEMS: usize = 12696;
/// `offsetof(buf_T,update_callbacks.size)`
pub const BUFFER_UPDATE_CALLBACKS_SIZE: usize = 12680;
/// `offsetof(buf_T,update_callbacks.capacity)`
pub const BUFFER_UPDATE_CALLBACKS_CAPACITY: usize = 12688;
/// `sizeof(buf_T)`
pub const BUFFER_OBJECT_SIZE: usize = 12752;
/// `BLN_NEW`
pub const NEW_BUFFER_FLAG: i32 = 8;
/// `BLN_CURBUF`
pub const CURRENT_BUFFER_CREATION_FLAG: i32 = 1;
/// `BLN_LISTED`
pub const LISTED_BUFFER_CREATION_FLAG: i32 = 2;
/// `BLN_NOOPT`
pub const NO_OPTIONS_CREATION_FLAG: i32 = 16;
/// `BLN_NOCURWIN`
pub const NO_WINDOW_CREATION_FLAG: i32 = 128;
/// `BCO_ENTER`
pub const COPY_OPTIONS_ENTER_FLAG: i32 = 1;
/// `BCO_ALWAYS`
pub const COPY_OPTIONS_ALWAYS_FLAG: i32 = 2;
/// `EVENT_BUFNEW`
pub const EVENT_BUFNEW: i32 = 9;
/// `kCallbackNone`
pub const CALLBACK_NONE_KIND: i32 = 0;
/// `EVENT_BUFWINLEAVE`
pub const EVENT_BUFWINLEAVE: i32 = 17;
/// `EVENT_BUFHIDDEN`
pub const EVENT_BUFHIDDEN: i32 = 6;
/// `STL_IN_TITLE`
pub const STATUSLINE_IN_TITLE: i32 = 2;
/// `STL_IN_ICON`
pub const STATUSLINE_IN_ICON: i32 = 1;
/// `offsetof(exarg_T,addr_count)`
pub const EX_ADDRESS_COUNT: usize = 80;
/// `offsetof(exarg_T,line2)`
pub const EX_LAST_LINE: usize = 88;
/// `CMD_unhide`
pub const UNHIDE_COMMAND: i32 = 496;
/// `CMD_sunhide`
pub const SPLIT_UNHIDE_COMMAND: i32 = 438;
/// `kOptJopFlagClean`
pub const JUMP_CLEAN_FLAG: u32 = 4;
/// `BF_NOTEDITED`
pub const BUFFER_NOTEDITED_FLAG: i32 = 8;
/// `offsetof(exarg_T,arg)`
pub const EX_ARGUMENT: usize = 0;
/// `MAXPATHL`
pub const LIST_NAME_CAPACITY: usize = 4096;
/// `DOBUF_LAST`
pub const BUFFER_LAST_START: i32 = 2;
/// `DOBUF_MOD`
pub const BUFFER_MODIFIED_START: i32 = 3;
/// `sizeof(xfmark_T)`
pub const EXTENDED_MARK_SIZE: usize = 48;
/// `offsetof(xfmark_T,fmark.fnum)`
pub const EXTENDED_MARK_NUMBER: usize = 12;
/// `BUF_DIFF_FILTER`
pub const COMPLETION_DIFF_FILTER: i32 = 8192;
/// `WILD_HOME_REPLACE`
pub const COMPLETION_HOME_REPLACE: i32 = 2;
/// `WILD_BUFLASTUSED`
pub const COMPLETION_LAST_USED: i32 = 4096;
/// `FUZZY_SCORE_NONE`
pub const COMPLETION_FUZZY_NONE: i32 = -2147483648;
/// `kOptBkcFlagYes`
pub const BACKUPCOPY_YES: u32 = 1;
/// `kOptBkcFlagAuto`
pub const BACKUPCOPY_AUTO: u32 = 2;
/// `kOptBkcFlagBreaksymlink`
pub const BACKUPCOPY_BREAK_SYMLINK: u32 = 8;
/// `kOptBkcFlagBreakhardlink`
pub const BACKUPCOPY_BREAK_HARDLINK: u32 = 16;
/// `offsetof(FileInfo,stat.st_uid)`
pub const FILE_INFO_UID: usize = 24;
/// `offsetof(FileInfo,stat.st_gid)`
pub const FILE_INFO_GID: usize = 32;
/// `offsetof(FileInfo,stat.st_mode)`
pub const FILE_INFO_MODE: usize = 8;
/// `offsetof(FileInfo,stat.st_atim.tv_sec)`
pub const FILE_INFO_ACCESS_SECONDS: usize = 96;
/// `offsetof(exarg_T,force_enc)`
pub const WRITE_EX_FORCE_ENCODING: usize = 148;
/// `offsetof(exarg_T,force_bin)`
pub const WRITE_EX_FORCE_BINARY: usize = 132;
/// `WRITEBUFSIZE`
pub const WRITE_BUFFER_SIZE: i32 = 256 * 1024;
/// `FORCE_BIN`
pub const WRITE_FORCE_BINARY: i32 = 1;
/// `ICONV_MULT`
pub const WRITE_ICONV_MULTIPLIER: usize = 8;
/// `EOL_UNIX`
pub const WRITE_EOL_UNIX: i32 = 0;
/// `EOL_DOS`
pub const WRITE_EOL_DOS: i32 = 1;
/// `EOL_MAC`
pub const WRITE_EOL_MAC: i32 = 2;
/// `O_WRONLY`
pub const WRITE_OPEN_BASE: i32 = 1;
/// `SHM_OVER`
pub const SHORTMESS_OVERWRITE_FLAG: i32 = 111;
/// `SHM_WRITE`
pub const SHORTMESS_WRITE_FLAG: i32 = 87;
/// `SHM_WRI`
pub const SHORTMESS_ABBREVIATION_FLAG: i32 = 119;
/// `offsetof(frame_T,fr_prev)`
pub const FRAME_PREV: usize = 40;
/// `offsetof(win_T,w_grid_alloc.handle)`
pub const GRID_HANDLE: usize = 10320;
/// `offsetof(win_T,w_viewport_invalid)`
pub const WIN_VIEWPORT_INVALID: usize = 564;
/// `offsetof(win_T,w_empty_rows)`
pub const WIN_EMPTY_ROWS: usize = 612;
/// `offsetof(win_T,w_p_fcs_chars.eob)`
pub const WIN_FILL_EOB: usize = 348;
/// `offsetof(win_T,w_redr_border)`
pub const WIN_BORDER_REDRAW: usize = 701;
/// `NO_LOCAL_UNDOLEVEL`
pub const NO_LOCAL_UNDO: i64 = -123456;
/// `KEYMAP_INIT`
pub const KEYMAP_INIT_FLAG: i16 = 1;
/// `offsetof(win_T,w_config.height)`
pub const WIN_CONFIG_HEIGHT: usize = 10436;
/// `offsetof(win_T,w_config.width)`
pub const WIN_CONFIG_WIDTH: usize = 10440;
/// `offsetof(win_T,w_width_request)`
pub const WIN_WIDTH_REQUEST: usize = 512;
/// `offsetof(win_T,w_height_request)`
pub const WIN_HEIGHT_REQUEST: usize = 508;
/// `offsetof(win_T, w_next)`
pub const WIN_NEXT: usize = 112;
/// `offsetof(win_T, handle)`
pub const WIN_HANDLE: usize = 0;
/// `offsetof(win_T, w_buffer)`
pub const WIN_BUFFER: usize = 8;
/// `offsetof(win_T, w_config.hide)`
pub const WIN_HIDE: usize = 10894;
/// `offsetof(win_T, w_config.focusable)`
pub const WIN_FOCUSABLE: usize = 10473;
/// `offsetof(win_T, w_floating)`
pub const WIN_FLOATING: usize = 10417;
/// `offsetof(win_T, w_p_pvw)`
pub const WIN_PREVIEW: usize = 996;
/// `offsetof(win_T, w_llist_ref)`
pub const WIN_LLIST: usize = 10936;
/// `offsetof(win_T, w_vars)`
pub const WIN_VARS: usize = 4152;
/// `offsetof(win_T, w_height)`
pub const WIN_HEIGHT: usize = 420;
/// `offsetof(win_T, w_width)`
pub const WIN_WIDTH: usize = 444;
/// `offsetof(win_T, w_view_height)`
pub const WIN_VIEW_HEIGHT: usize = 500;
/// `offsetof(win_T, w_view_width)`
pub const WIN_VIEW_WIDTH: usize = 504;
/// `offsetof(win_T, w_status_height)`
pub const WIN_STATUS_HEIGHT: usize = 432;
/// `offsetof(win_T, w_winbar_height)`
pub const WIN_BAR_HEIGHT: usize = 436;
/// `offsetof(win_T, w_winrow)`
pub const WIN_ROW: usize = 416;
/// `offsetof(win_T, w_wincol)`
pub const WIN_COL: usize = 440;
/// `offsetof(win_T, w_topline)`
pub const WIN_TOPLINE: usize = 364;
/// `offsetof(win_T, w_botline)`
pub const WIN_BOTLINE: usize = 608;
/// `offsetof(win_T, w_leftcol)`
pub const WIN_LEFTCOL: usize = 384;
/// `offsetof(win_T, w_skipcol)`
pub const WIN_SKIPCOL: usize = 388;
/// `offsetof(win_T, w_topfill)`
pub const WIN_TOPFILL: usize = 372;
/// `offsetof(win_T, w_curswant)`
pub const WIN_CURSWANT: usize = 148;
/// `offsetof(win_T, w_set_curswant)`
pub const WIN_SET_CURSWANT: usize = 152;
/// `offsetof(win_T, w_wcol)`
pub const WIN_WCOL: usize = 604;
/// `offsetof(win_T, w_wrow)`
pub const WIN_WROW: usize = 600;
/// `offsetof(tabpage_T, tp_next)`
pub const TAB_NEXT: usize = 8;
/// `offsetof(tabpage_T, tp_curwin)`
pub const TAB_CURRENT: usize = 24;
/// `offsetof(tabpage_T, tp_firstwin)`
pub const TAB_FIRST: usize = 40;
/// `offsetof(tabpage_T, tp_prevwin)`
pub const TAB_PREV: usize = 32;
/// `offsetof(tabpage_T, tp_vars)`
pub const TAB_VARS: usize = 216;
/// `offsetof(tabpage_T, tp_topframe)`
pub const TAB_FRAME: usize = 16;
/// `offsetof(buf_T, b_fnum)`
pub const BUF_NUMBER: usize = 0;
/// `offsetof(buf_T, b_ml.ml_line_count)`
pub const BUF_LINES: usize = 8;
/// `offsetof(frame_T, fr_layout)`
pub const FRAME_LAYOUT: usize = 0;
/// `offsetof(frame_T, fr_win)`
pub const FRAME_WIN: usize = 56;
/// `offsetof(frame_T, fr_child)`
pub const FRAME_CHILD: usize = 48;
/// `offsetof(frame_T, fr_next)`
pub const FRAME_NEXT: usize = 32;
/// `offsetof(win_T,w_localdir)`
pub const WIN_LOCALDIR: usize = 792;
/// `offsetof(tabpage_T,tp_localdir)`
pub const TAB_LOCALDIR: usize = 224;
/// `offsetof(buf_T,b_sfname)`
pub const BUF_SFNAME: usize = 168;
/// `offsetof(buf_T,b_fname)`
pub const BUF_FNAME: usize = 176;
/// `offsetof(win_T,w_redr_status)`
pub const WIN_REDR_STATUS: usize = 700;
/// `MAXPATHL`
pub const PATH_SIZE: usize = 4096;
/// `offsetof(win_T,w_frame)`
pub const WIN_FRAME: usize = 128;
/// `offsetof(win_T,w_prev)`
pub const WIN_PREV: usize = 104;
/// `offsetof(win_T,w_p_wfh)`
pub const WIN_FIXHEIGHT: usize = 988;
/// `offsetof(win_T,w_p_wfb)`
pub const WIN_FIXBUF: usize = 984;
/// `offsetof(win_T,w_vsep_width)`
pub const WIN_VSEP: usize = 452;
/// `offsetof(win_T,w_hsep_height)`
pub const WIN_HSEP: usize = 448;
/// `offsetof(frame_T,fr_parent)`
pub const FRAME_PARENT: usize = 24;
/// `offsetof(frame_T,fr_height)`
pub const FRAME_HEIGHT: usize = 12;
/// `offsetof(frame_T,fr_width)`
pub const FRAME_WIDTH: usize = 4;
/// `offsetof(win_T,w_p_wbr)`
pub const WIN_LOCALBAR: usize = 1088;
/// `offsetof(win_T,w_status_click_defs)`
pub const WIN_STATUS_CLICK: usize = 10944;
/// `offsetof(win_T,w_status_click_defs_size)`
pub const WIN_STATUS_CLICK_SIZE: usize = 10952;
/// `offsetof(win_T,w_winbar_click_defs)`
pub const WIN_BAR_CLICK: usize = 10960;
/// `offsetof(win_T,w_winbar_click_defs_size)`
pub const WIN_BAR_CLICK_SIZE: usize = 10968;
/// `UPD_NOT_VALID`
pub const UPDATE_INVALID: i32 = 40;
/// `offsetof(win_T,w_valid)`
pub const WIN_VALID: usize = 540;
/// `offsetof(win_T,w_winrow_off)`
pub const WIN_ROW_OFFSET: usize = 492;
/// `offsetof(win_T,w_p_fdc)`
pub const WIN_FOLDCOLUMN: usize = 832;
/// `offsetof(win_T,w_p_scb)`
pub const WIN_SCROLLBIND: usize = 1096;
/// `offsetof(win_T,w_lines_valid)`
pub const WIN_LINES_VALID: usize = 620;
/// `offsetof(win_T,w_border_adj)`
pub const WIN_BORDER_ADJ: usize = 516;
/// `offsetof(win_T,w_wincol_off)`
pub const WIN_COL_OFFSET: usize = 496;
/// `offsetof(win_T,w_p_scr)`
pub const WIN_SCROLL: usize = 1024;
/// `offsetof(buf_T,terminal)`
pub const BUF_TERMINAL: usize = 12480;
/// `offsetof(win_T,w_p_cole)`
pub const WIN_CONCEAL: usize = 1128;
/// `offsetof(win_T,w_grid_alloc)`
pub const WIN_GRID: usize = 10320;
/// `offsetof(buf_T,b_prompt_insert)`
pub const BUF_PROMPT_INSERT: usize = 11220;
/// `offsetof(win_T,w_alist)`
pub const WIN_ALIST: usize = 776;
/// `offsetof(win_T,w_arg_idx)`
pub const WIN_ARG_INDEX: usize = 784;
/// `WSP_VERT`
pub const SPLIT_VERTICAL: i32 = 2;
/// `offsetof(buf_T,b_nwindows)`
pub const BUF_WINDOWS: usize = 136;
/// `offsetof(win_T,w_llist_ref)`
pub const WIN_LLIST_REF: usize = 10936;
/// `offsetof(buf_T,b_p_bl)`
pub const BUF_LISTED: usize = 10172;
/// `offsetof(win_T,w_locked)`
pub const WIN_LOCKED: usize = 120;
/// `kOptSwbFlagUseopen`
pub const SWITCHBUF_USEOPEN: u32 = 1;
/// `kOptSwbFlagUsetab`
pub const SWITCHBUF_USETAB: u32 = 2;
/// `offsetof(buf_T,b_locked)`
pub const BUFFER_LOCKED: usize = 144;
/// `CMD_SIZE`
pub const COMMAND_SIZE: i32 = crate::EX_COMMAND_COUNT;
/// `sizeof(WinConfig)`
pub const CONFIG_SIZE: usize = 480;
/// `offsetof(WinConfig,_cmdline_offset)`
pub const CONFIG_CMDLINE_OFFSET: usize = 472;
/// `offsetof(win_T,w_winvar)`
pub const WIN_WINVAR: usize = 4128;
/// `offsetof(tabpage_T,tp_winvar)`
pub const TAB_WINVAR: usize = 192;
/// `offsetof(tabpage_T,handle)`
pub const TAB_HANDLE: usize = 0;
/// `offsetof(tabpage_T,tp_diff_invalid)`
pub const TAB_DIFF_INVALID: usize = 160;
/// `offsetof(win_T,w_scbind_pos)`
pub const WIN_SCBIND_POS: usize = 4120;
/// `offsetof(win_T,w_config)`
pub const WIN_CONFIG: usize = 10424;
/// `offsetof(win_T,w_ns_hl)`
pub const WIN_NS_HL: usize = 24;
/// `offsetof(win_T,w_p_so)`
pub const WIN_SCROLLOFF: usize = 1160;
/// `offsetof(win_T,w_p_crb)`
pub const WIN_CURSORBIND: usize = 1136;
/// `offsetof(win_T,w_onebuf_opt)`
pub const WIN_ONEBUF_OPTIONS: usize = 808;
/// `offsetof(win_T,w_lines)`
pub const WIN_LINES: usize = 624;
/// `offsetof(win_T,w_statuscol_click_defs)`
pub const WIN_STATUSCOL_CLICK: usize = 10976;
/// `offsetof(win_T,w_statuscol_click_defs_size)`
pub const WIN_STATUSCOL_CLICK_SIZE: usize = 10984;
/// `offsetof(buf_T,b_next)`
pub const BUFFER_NEXT: usize = 120;
/// `offsetof(buf_T,b_wininfo.size)`
pub const BUFFER_INFOS_SIZE: usize = 288;
/// `offsetof(buf_T,b_wininfo.items)`
pub const BUFFER_INFOS_ITEMS: usize = 304;
/// `0x01`
pub const ENTER_UNDO: i32 = 1;
/// `EVENT_WINNEW`
pub const EVENT_WINNEW: i32 = 141;
/// `offsetof(WinConfig,width)`
pub const CONFIG_WIDTH: usize = 16;
/// `offsetof(WinConfig,height)`
pub const CONFIG_HEIGHT: usize = 12;
/// `offsetof(WinConfig,mouse)`
pub const CONFIG_MOUSE: usize = 50;
/// `offsetof(win_T,w_redr_type)`
pub const WIN_REDRAW_TYPE: usize = 684;
/// `offsetof(win_T,w_p_diff)`
pub const WIN_DIFF: usize = 824;
/// `offsetof(WinConfig,row)`
pub const CONFIG_ROW: usize = 24;
/// `offsetof(WinConfig,col)`
pub const CONFIG_COL: usize = 32;
/// `offsetof(WinConfig,anchor)`
pub const CONFIG_ANCHOR: usize = 40;
/// `offsetof(WinConfig,hide)`
pub const CONFIG_HIDE: usize = 470;
/// `offsetof(win_T,w_grid)`
pub const WIN_GRIDVIEW: usize = 10304;
/// `offsetof(win_T,w_p_stl)`
pub const WIN_STATUSLINE: usize = 1080;
/// `offsetof(win_T,w_p_nu)`
pub const WIN_NUMBER: usize = 952;
/// `offsetof(win_T,w_p_rnu)`
pub const WIN_RELATIVENUMBER: usize = 956;
/// `offsetof(win_T,w_p_cul)`
pub const WIN_CURSORLINE: usize = 1044;
/// `offsetof(win_T,w_p_cuc)`
pub const WIN_CURSORCOLUMN: usize = 1040;
/// `offsetof(win_T,w_p_list)`
pub const WIN_LIST: usize = 948;
/// `offsetof(win_T,w_p_stc)`
pub const WIN_STATUSCOLUMN: usize = 1072;
/// `offsetof(win_T,w_float_is_info)`
pub const WIN_FLOAT_INFO: usize = 10418;
/// `offsetof(win_T,w_p_wrap)`
pub const WIN_WRAP: usize = 1108;
/// `offsetof(WinConfig,border)`
pub const CONFIG_BORDER: usize = 64;
/// `offsetof(WinConfig,border_hl_ids)`
pub const CONFIG_BORDER_HL: usize = 324;
/// `offsetof(WinConfig,border_chars)`
pub const CONFIG_BORDER_CHARS: usize = 66;
/// `sizeof(((WinConfig *)0)->border_chars[0])`
pub const CONFIG_BORDER_CHAR_SIZE: usize = 32;
/// `offsetof(buf_T,b_ml.ml_mfp)`
pub const BUFFER_MEMFILE: usize = 16;
/// `offsetof(buf_T,b_p_bh)`
pub const BUFFER_HIDDEN: usize = 10144;
/// `offsetof(fmark_T,mark)`
pub const FMARK_POSITION: usize = 0;
/// `offsetof(win_T,w_p_fdl)`
pub const WINDOW_FOLDLEVEL: usize = 872;
/// `offsetof(buf_T,b_flags)`
pub const BUFFER_FLAGS: usize = 140;
/// `offsetof(buf_T,b_last_used)`
pub const BUFFER_LAST_USED: usize = 376;
/// `BF_DUMMY`
pub const DUMMY_BUFFER_FLAG: i32 = 128;
/// `offsetof(buf_T,b_saving)`
pub const BUFFER_SAVING: usize = 272;
/// `offsetof(buf_T,b_ml.ml_flags)`
pub const BUFFER_MLFLAGS: usize = 40;
/// `offsetof(buf_T,b_p_eof)`
pub const BUFFER_EOF: usize = 10376;
/// `offsetof(buf_T,b_start_eof)`
pub const BUFFER_START_EOF: usize = 11104;
/// `offsetof(buf_T,b_p_eol)`
pub const BUFFER_EOL: usize = 10380;
/// `offsetof(buf_T,b_start_eol)`
pub const BUFFER_START_EOL: usize = 11108;
/// `offsetof(buf_T,b_p_bomb)`
pub const BUFFER_BOM: usize = 10140;
/// `offsetof(buf_T,b_start_bomb)`
pub const BUFFER_START_BOM: usize = 11132;
/// `ML_EMPTY`
pub const EMPTY_ML_FLAG: i32 = 1;
/// `offsetof(buf_T,b_p_bin)`
pub const BUFFER_BINARY: usize = 10136;
/// `offsetof(buf_T,b_no_eol_lnum)`
pub const BUFFER_NOEOL_LINE: usize = 11100;
/// `offsetof(buf_T,b_vars)`
pub const BUFFER_VARS: usize = 11160;
/// `offsetof(buf_T,changedtick_di.di_tv)`
pub const BUFFER_TICK_VALUE: usize = 216;
/// `offsetof(buf_T,b_p_bt)`
pub const CLEANUP_B_P_BT: usize = 10152;
/// `offsetof(buf_T,b_p_sua)`
pub const CLEANUP_B_P_SUA: usize = 10664;
/// `offsetof(buf_T,b_p_ar)`
pub const CLEANUP_B_P_AR: usize = 10848;
/// `offsetof(buf_T,b_start_fenc)`
pub const BUFFER_START_ENCODING: usize = 11120;
/// `offsetof(buf_T,b_mtime_read)`
pub const READ_MTIME: usize = 344;
/// `offsetof(buf_T,b_mtime_read_ns)`
pub const READ_MTIME_NS: usize = 352;
/// `kOptSwbFlagVsplit`
pub const SWITCHBUF_VSPLIT: u32 = 16;
/// `kOptSwbFlagNewtab`
pub const SWITCHBUF_NEWTAB: u32 = 8;
/// `offsetof(buf_T,additional_data)`
pub const BUFFER_ADDITIONAL: usize = 12488;
/// `offsetof(buf_T,b_last_cursor)`
pub const BUFFER_LAST_CURSOR: usize = 1464;
/// `offsetof(buf_T,b_changelist)`
pub const BUFFER_CHANGE_MARKS: usize = 1584;
/// `offsetof(buf_T,b_changelistlen)`
pub const BUFFER_CHANGE_COUNT: usize = 5584;
/// `offsetof(buf_T,b_help)`
pub const BUFFER_HELP: usize = 11170;
/// `offsetof(buf_T,b_p_ft)`
pub const BUFFER_FILETYPE: usize = 10416;
/// `SEA_QUIT`
pub const SWAP_QUIT: i32 = 2;
/// `DOBUF_FORCEIT`
pub const FORCE_BUFFER_FLAG: i32 = 1;
/// `BLN_DUMMY`
pub const DUMMY_CREATION_FLAGS: i32 = 4;
/// `offsetof(buf_T,b_p_ro)`
pub const BUFFER_READONLY: usize = 10616;
/// `offsetof(buf_T,b_modified_was_set)`
pub const BUFFER_MODIFIED_SET: usize = 7741;
/// `offsetof(buf_T,b_last_changedtick)`
pub const BUFFER_LAST_TICK: usize = 248;
/// `offsetof(buf_T,b_last_changedtick_i)`
pub const BUFFER_LAST_INSERT_TICK: usize = 256;
/// `BF_CHECK_RO`
pub const BUFFER_CHECK_READONLY_FLAG: i32 = 2;
/// `MF_DIRTY_YES`
pub const MEMFILE_DIRTY_YES: i32 = 1;
/// `MF_DIRTY_YES_NOSYNC`
pub const MEMFILE_DIRTY_NOSYNC: i32 = 2;
/// `READ_NOFILE`
pub const BUFFER_READ_NOFILE: i32 = 256;
/// `CMOD_LOCKMARKS`
pub const LOCK_MARKS_FLAG: i32 = 2048;
/// `BF_NEW`
pub const BUFFER_NEW_FLAG: i32 = 16;
/// `offsetof(buf_T,b_op_start)`
pub const BUFFER_OPERATION_START: usize = 7704;
/// `offsetof(buf_T,b_op_end)`
pub const BUFFER_OPERATION_END: usize = 7728;
/// `offsetof(buf_T,b_changed)`
pub const BUFFER_CHANGED_FLAG: usize = 208;
/// `offsetof(buf_T,b_p_initialized)`
pub const BUFFER_OPTIONS_INITIALIZED: usize = 7888;
/// `BLN_DUMMY`
pub const DUMMY_BUFFER_CREATION_FLAG: i32 = 4;
/// `offsetof(win_T,w_virtcol)`
pub const WINDOW_VIRTUAL_COLUMN: usize = 596;
/// `offsetof(buf_T,b_p_ma)`
pub const BUFFER_MODIFIABLE: usize = 10584;
/// `offsetof(FileInfo,stat.st_mtim.tv_sec)`
pub const FILE_INFO_MODIFIED_SECONDS: usize = 112;
/// `offsetof(buf_T,b_p_udf)`
pub const BUFFER_UNDOFILE: usize = 10936;
/// `offsetof(buf_T,b_mtime)`
pub const BUFFER_MODIFIED_SECONDS: usize = 328;
/// `offsetof(buf_T,b_mtime_ns)`
pub const BUFFER_MODIFIED_NANOSECONDS: usize = 336;
/// `WEE_TRIGGER_ENTER_AUTOCMDS`
pub const ENTER_AUTOCMD: i32 = 8;
/// `WEE_TRIGGER_LEAVE_AUTOCMDS`
pub const LEAVE_AUTOCMD: i32 = 16;

/// `win_T` jumplist layout (formerly `MarkHost::win_jump*` fields).
pub const WIN_JUMPLIST: usize = 4184;
pub const WIN_JUMPLIST_LEN: usize = 8984;
pub const WIN_JUMPLIST_IDX: usize = 8988;
