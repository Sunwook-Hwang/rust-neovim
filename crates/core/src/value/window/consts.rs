//! Compile-time values of the former `WindowHost` offset and scalar fields (Phase 3B Wave 2).
//! Each was filled with the literal below by the `reovim_window_host` initializer; the doc comment
//! names the C expression it equals (`tests/options_window_offset_const_verify.py`).

/// `offsetof(tabpage_T, tp_lastwin)`
pub(crate) const TAB_LAST: usize = 48;
/// `FR_ROW`
pub(crate) const FRAME_ROW: i32 = 1;
/// `offsetof(win_execute_T,wp)`
pub(crate) const EXEC_WIN: usize = 0;
/// `offsetof(win_execute_T,curpos)`
pub(crate) const EXEC_POS: usize = 8;
/// `offsetof(win_execute_T,cwd)`
pub(crate) const EXEC_CWD: usize = 20;
/// `offsetof(win_execute_T,cwd_status)`
pub(crate) const EXEC_STATUS: usize = 4116;
/// `offsetof(win_execute_T,apply_acd)`
pub(crate) const EXEC_ACD: usize = 4120;
/// `offsetof(win_execute_T,save_sfname)`
pub(crate) const EXEC_SFNAME: usize = 4128;
/// `offsetof(win_execute_T,switchwin)`
pub(crate) const EXEC_SWITCH: usize = 4136;
/// `sizeof(win_execute_T)`
pub(crate) const EXEC_SIZE: usize = 4160;
/// `offsetof(win_T,w_p_wfw)`
pub(crate) const WIN_FIXWIDTH: usize = 992;
/// `offsetof(win_T,w_fraction)`
pub(crate) const WIN_FRACTION: usize = 10904;
/// `offsetof(tabpage_T,tp_snapshot)`
pub(crate) const TAB_SNAPSHOT: usize = 168;
/// `sizeof(frame_T)`
pub(crate) const FRAME_SIZE: usize = 64;
/// `FRACTION_MULT`
pub(crate) const FRACTION_MULT: i32 = 16384;
/// `offsetof(win_T,w_pos_changed)`
pub(crate) const WIN_POS_CHANGED: usize = 10416;
/// `offsetof(win_T,w_config.relative)`
pub(crate) const WIN_RELATIVE: usize = 10468;
/// `offsetof(tabpage_T,tp_ch_used)`
pub(crate) const TAB_CH_USED: usize = 72;
/// `kFloatRelativeWindow`
pub(crate) const RELATIVE_WINDOW: i32 = 1;
/// `offsetof(win_T,w_prev_height)`
pub(crate) const WIN_PREV_HEIGHT: usize = 428;
/// `UPD_VALID`
pub(crate) const UPDATE_VALID: i32 = 10;
/// `UPD_SOME_VALID`
pub(crate) const UPDATE_SOME: i32 = 35;
/// `NOTDONE`
pub(crate) const NOTDONE: i32 = 2;
/// `offsetof(win_T,w_save_cursor.w_cursor_save)`
pub(crate) const WIN_SAVED_CURSOR: usize = 464;
/// `offsetof(win_T,w_save_cursor.w_cursor_corr)`
pub(crate) const WIN_CORRECTED_CURSOR: usize = 476;
/// `offsetof(win_T,w_save_cursor.w_topline_save)`
pub(crate) const WIN_SAVED_TOPLINE: usize = 456;
/// `offsetof(win_T,w_save_cursor.w_topline_corr)`
pub(crate) const WIN_CORRECTED_TOPLINE: usize = 460;
/// `kOptTclFlagUselast`
pub(crate) const TABCLOSE_USELAST: u32 = 2;
/// `kOptTclFlagLeft`
pub(crate) const TABCLOSE_LEFT: u32 = 1;
/// `offsetof(win_T,w_height_outer)`
pub(crate) const WIN_OUTER_HEIGHT: usize = 532;
/// `offsetof(win_T,w_width_outer)`
pub(crate) const WIN_OUTER_WIDTH: usize = 536;
/// `offsetof(win_T,w_last_topline)`
pub(crate) const WIN_LAST_TOPLINE: usize = 392;
/// `offsetof(win_T,w_last_topfill)`
pub(crate) const WIN_LAST_TOPFILL: usize = 396;
/// `offsetof(win_T,w_last_leftcol)`
pub(crate) const WIN_LAST_LEFTCOL: usize = 400;
/// `offsetof(win_T,w_last_skipcol)`
pub(crate) const WIN_LAST_SKIPCOL: usize = 404;
/// `offsetof(win_T,w_last_width)`
pub(crate) const WIN_LAST_WIDTH: usize = 408;
/// `offsetof(win_T,w_last_height)`
pub(crate) const WIN_LAST_HEIGHT: usize = 412;
/// `offsetof(win_T,w_prev_fraction_row)`
pub(crate) const WIN_PREV_FRACTION_ROW: usize = 10908;
/// `offsetof(win_T,w_p_script_ctx[kWinOptScroll].sc_sid)`
pub(crate) const WIN_SCROLL_SID: usize = 2016;
/// `offsetof(win_T,w_p_script_ctx[kWinOptScroll].sc_lnum)`
pub(crate) const WIN_SCROLL_LNUM: usize = 2024;
/// `SID_WINLAYOUT`
pub(crate) const LAYOUT_SID: i32 = -7;
/// `offsetof(win_T,w_do_win_fix_cursor)`
pub(crate) const WIN_FIX_CURSOR_PENDING: usize = 488;
/// `offsetof(win_T,w_prev_winrow)`
pub(crate) const WIN_PREV_ROW: usize = 424;
/// `VALID_WCOL`
pub(crate) const VALID_WCOL: i32 = 2;
/// `VALID_CROW`
pub(crate) const VALID_CROW: i32 = 16;
/// `MODE_NORMAL|MODE_CMDLINE|MODE_TERMINAL`
pub(crate) const NORMAL_MODES: i32 = 137;
/// `offsetof(win_T,w_config.external)`
pub(crate) const WIN_EXTERNAL: usize = 10472;
/// `MODE_INSERT`
pub(crate) const INSERT_MODE: i32 = 16;
/// `offsetof(tabpage_T,tp_old_Rows_avail)`
pub(crate) const TAB_OLD_ROWS: usize = 56;
/// `offsetof(tabpage_T,tp_old_Columns)`
pub(crate) const TAB_OLD_COLUMNS: usize = 64;
/// `WEE_CURWIN_INVALID`
pub(crate) const ENTER_INVALID: i32 = 2;
/// `EVENT_BUFLEAVE`
pub(crate) const EVENT_BUFLEAVE: i32 = 7;
/// `EVENT_WINLEAVE`
pub(crate) const EVENT_WINLEAVE: i32 = 140;
/// `EVENT_TABLEAVE`
pub(crate) const EVENT_TABLEAVE: i32 = 114;
/// `EVENT_TABENTER`
pub(crate) const EVENT_TABENTER: i32 = 113;
/// `EVENT_BUFENTER`
pub(crate) const EVENT_BUFENTER: i32 = 3;
/// `offsetof(win_T,w_pcmark)`
pub(crate) const WIN_PCMARK: usize = 4160;
/// `offsetof(win_T,w_prev_pcmark)`
pub(crate) const WIN_PREV_PCMARK: usize = 4172;
/// `offsetof(win_T,w_s)`
pub(crate) const WIN_SYNTAX: usize = 16;
/// `offsetof(buf_T,b_s)`
pub(crate) const BUF_SYNTAX: usize = 11264;
/// `offsetof(alist_T,al_refcount)`
pub(crate) const ALIST_REFS: usize = 24;
/// `offsetof(tabpage_T,tp_prevdir)`
pub(crate) const TAB_PREVDIR: usize = 232;
/// `offsetof(WinInfo,wi_optset)`
pub(crate) const INFO_OPTSET: usize = 48;
/// `offsetof(WinInfo,wi_opt)`
pub(crate) const INFO_OPTIONS: usize = 56;
/// `offsetof(WinInfo,wi_folds)`
pub(crate) const INFO_FOLDS: usize = 1704;
/// `sizeof(((win_T *)0)->w_grid_alloc)`
pub(crate) const GRID_SIZE: usize = 96;
/// `SNAP_COUNT`
pub(crate) const SNAPSHOT_COUNT: i32 = 3;
/// `offsetof(win_T,w_p_cc)`
pub(crate) const WIN_COLORCOLUMN: usize = 1056;
/// `offsetof(win_T,w_p_cc_cols)`
pub(crate) const WIN_COLORCOLUMNS: usize = 4088;
/// `offsetof(buf_T,b_p_tw)`
pub(crate) const BUF_TEXTWIDTH: usize = 10704;
/// `offsetof(win_T,w_grid_alloc.pending_comp_index_update)`
pub(crate) const GRID_PENDING: usize = 10409;
/// `offsetof(win_T,w_grid_alloc.chars)`
pub(crate) const GRID_CHARS: usize = 10328;
/// `WSP_ABOVE`
pub(crate) const SPLIT_ABOVE: i32 = 128;
/// `WSP_TOP`
pub(crate) const SPLIT_TOP: i32 = 8;
/// `WSP_BOT`
pub(crate) const SPLIT_BOTTOM: i32 = 16;
/// `WSP_HELP`
pub(crate) const SPLIT_HELP: i32 = 32;
/// `WSP_QUICKFIX`
pub(crate) const SPLIT_QUICKFIX: i32 = 1024;
/// `SNAP_HELP_IDX`
pub(crate) const SNAPSHOT_HELP: i32 = 0;
/// `SNAP_QUICKFIX_IDX`
pub(crate) const SNAPSHOT_QUICKFIX: i32 = 2;
/// `offsetof(win_T,w_prevdir)`
pub(crate) const WIN_PREVDIR: usize = 800;
/// `offsetof(win_T,w_alt_fnum)`
pub(crate) const WIN_ALT_FNUM: usize = 768;
/// `offsetof(win_T,w_tagstack)`
pub(crate) const WIN_TAGSTACK: usize = 9016;
/// `offsetof(win_T,w_tagstacklen)`
pub(crate) const WIN_TAGSTACK_LEN: usize = 10300;
/// `offsetof(win_T,w_tagstackidx)`
pub(crate) const WIN_TAGSTACK_INDEX: usize = 10296;
/// `offsetof(win_T,w_changelistidx)`
pub(crate) const WIN_CHANGELIST_INDEX: usize = 8992;
/// `offsetof(taggy_T,tagname)`
pub(crate) const TAG_NAME: usize = 0;
/// `offsetof(taggy_T,user_data)`
pub(crate) const TAG_USER_DATA: usize = 56;
/// `sizeof(taggy_T)`
pub(crate) const TAG_SIZE: usize = 64;
/// `WSP_NEWLOC`
pub(crate) const SPLIT_NEWLOC: i32 = 256;
/// `offsetof(buf_T,b_locked_split)`
pub(crate) const BUFFER_SPLIT_LOCK: usize = 148;
/// `CMD_tabnew`
pub(crate) const COMMAND_TABNEW: i32 = 462;
/// `kErrorTypeNone`
pub(crate) const ERROR_NONE: i32 = -1;
/// `offsetof(frame_T,fr_newheight)`
pub(crate) const FRAME_NEW_HEIGHT: usize = 16;
/// `offsetof(frame_T,fr_newwidth)`
pub(crate) const FRAME_NEW_WIDTH: usize = 8;
/// `EVENT_TABCLOSEDPRE`
pub(crate) const EVENT_TABCLOSEDPRE: i32 = 112;
/// `EVENT_WINCLOSED`
pub(crate) const EVENT_WINCLOSED: i32 = 138;
/// `EVENT_WINNEWPRE`
pub(crate) const EVENT_WINNEWPRE: i32 = 142;
/// `Ctrl_C`
pub(crate) const CTRL_C: i32 = 3;
/// `EVENT_TABNEWENTERED`
pub(crate) const EVENT_TABNEWENTERED: i32 = 116;
/// `EVENT_WINENTER`
pub(crate) const EVENT_WINENTER: i32 = 139;
/// `sizeof(aucmdwin_T)`
pub(crate) const AUCMD_SIZE: usize = 16;
/// `offsetof(aucmdwin_T,auc_win)`
pub(crate) const AUCMD_WINDOW: usize = 0;
/// `offsetof(WinConfig,title_chunks)`
pub(crate) const CONFIG_TITLE: usize = 400;
/// `offsetof(WinConfig,footer_chunks)`
pub(crate) const CONFIG_FOOTER: usize = 440;
/// `offsetof(WinConfig,style)`
pub(crate) const CONFIG_STYLE: usize = 60;
/// `offsetof(VirtText,items)`
pub(crate) const TEXT_ITEMS: usize = 16;
/// `offsetof(win_T,w_grid_alloc.mouse_enabled)`
pub(crate) const GRID_MOUSE: usize = 10379;
/// `offsetof(win_T,w_viewport_last_topline)`
pub(crate) const WIN_VIEWPORT_TOPLINE: usize = 568;
/// `offsetof(win_T,w_allbuf_opt.wo_so)`
pub(crate) const WIN_ALL_SCROLLOFF: usize = 2800;
/// `offsetof(win_T,w_p_siso)`
pub(crate) const WIN_SIDESCROLLOFF: usize = 1152;
/// `offsetof(win_T,w_allbuf_opt.wo_siso)`
pub(crate) const WIN_ALL_SIDESCROLLOFF: usize = 2792;
/// `offsetof(win_T,w_next_match_id)`
pub(crate) const WIN_NEXT_MATCH_ID: usize = 9008;
/// `sizeof(tabpage_T)`
pub(crate) const TAB_SIZE: usize = 240;
/// `sizeof(win_T)`
pub(crate) const WIN_SIZE: usize = 10992;
/// `offsetof(win_T,w_allbuf_opt)`
pub(crate) const WIN_ALLBUF_OPTIONS: usize = 2448;
/// `offsetof(win_T,w_p_lcs_chars.multispace)`
pub(crate) const WIN_MULTISPACE: usize = 256;
/// `offsetof(win_T,w_p_lcs_chars.leadmultispace)`
pub(crate) const WIN_LEADMULTISPACE: usize = 264;
/// `offsetof(WinInfo,wi_win)`
pub(crate) const INFO_WINDOW: usize = 0;
/// `kWinStyleMinimal`
pub(crate) const MINIMAL_STYLE: i32 = 1;
/// `0x04`
pub(crate) const ENTER_NEW: i32 = 4;
/// `EVENT_TABNEW`
pub(crate) const EVENT_TABNEW: i32 = 115;
/// `offsetof(win_T,w_hl_attr_normal)`
pub(crate) const WIN_NORMAL_ATTR: usize = 92;
/// `offsetof(win_T,w_hl_attr_normalnc)`
pub(crate) const WIN_NORMALNC_ATTR: usize = 96;
/// `CMOD_CONFIRM`
pub(crate) const CONFIRM_FLAG: i32 = 128;
/// `offsetof(WinConfig,focusable)`
pub(crate) const CONFIG_FOCUSABLE: usize = 49;
/// `offsetof(win_T,w_viewport_last_botline)`
pub(crate) const WIN_VIEWPORT_BOTLINE: usize = 572;
/// `offsetof(win_T,w_viewport_last_topfill)`
pub(crate) const WIN_VIEWPORT_TOPFILL: usize = 576;
/// `offsetof(win_T,w_viewport_last_skipcol)`
pub(crate) const WIN_VIEWPORT_SKIPCOL: usize = 580;
/// `EVENT_WINRESIZED`
pub(crate) const EVENT_WINRESIZED: i32 = 143;
/// `EVENT_WINSCROLLED`
pub(crate) const EVENT_WINSCROLLED: i32 = 144;
/// `offsetof(tabpage_T,tp_did_tabclosedpre)`
pub(crate) const TAB_CLOSED_PRE: usize = 80;
/// `CMD_close`
pub(crate) const COMMAND_CLOSE: i32 = 79;
/// `DOBUF_UNLOAD`
pub(crate) const UNLOAD_BUFFER: i32 = 2;
/// `EVENT_TABCLOSED`
pub(crate) const EVENT_TABCLOSED: i32 = 111;
/// `offsetof(WinConfig,window)`
pub(crate) const CONFIG_WINDOW: usize = 0;
/// `offsetof(WinConfig,bufpos)`
pub(crate) const CONFIG_BUFPOS: usize = 4;
/// `offsetof(WinConfig,fixed)`
pub(crate) const CONFIG_FIXED: usize = 469;
/// `offsetof(WinConfig,external)`
pub(crate) const CONFIG_EXTERNAL: usize = 48;
/// `offsetof(WinConfig,relative)`
pub(crate) const CONFIG_RELATIVE: usize = 44;
/// `offsetof(WinConfig,zindex)`
pub(crate) const CONFIG_ZINDEX: usize = 56;
/// `offsetof(ScreenGrid,comp_row)`
pub(crate) const GRID_COMP_ROW: usize = 64;
/// `offsetof(ScreenGrid,comp_col)`
pub(crate) const GRID_COMP_COL: usize = 68;
/// `offsetof(ScreenGrid,comp_index)`
pub(crate) const GRID_COMP_INDEX: usize = 80;
/// `offsetof(ScreenGrid,zindex)`
pub(crate) const GRID_ZINDEX: usize = 60;
/// `offsetof(ScreenGrid,valid)`
pub(crate) const GRID_VALID: usize = 56;
/// `kFloatRelativeLaststatus`
pub(crate) const RELATIVE_LASTSTATUS: i32 = 5;
/// `kFloatRelativeTabline`
pub(crate) const RELATIVE_TABLINE: i32 = 4;
/// `kFloatAnchorEast`
pub(crate) const ANCHOR_EAST: i32 = 1;
/// `kFloatAnchorSouth`
pub(crate) const ANCHOR_SOUTH: i32 = 2;
/// `kZIndexMessages`
pub(crate) const MESSAGES_ZINDEX: i32 = 200;
/// `WSP_ROOM`
pub(crate) const SPLIT_ROOM: i32 = 1;
/// `WSP_BELOW`
pub(crate) const SPLIT_BELOW_FLAG: i32 = 64;
/// `WSP_NOENTER`
pub(crate) const SPLIT_NOENTER: i32 = 512;
/// `WSP_HOR`
pub(crate) const SPLIT_HORIZONTAL: i32 = 4;
/// `K_DOWN`
pub(crate) const KEY_DOWN: i32 = -25707;
/// `K_UP`
pub(crate) const KEY_UP: i32 = -30059;
/// `K_LEFT`
pub(crate) const KEY_LEFT: i32 = -27755;
/// `K_RIGHT`
pub(crate) const KEY_RIGHT: i32 = -29291;
/// `K_BS`
pub(crate) const KEY_BACKSPACE: i32 = -25195;
/// `K_KENTER`
pub(crate) const KEY_ENTER: i32 = -16715;
/// `offsetof(ScreenGrid,handle)`
pub(crate) const SCREEN_HANDLE: usize = 0;
/// `offsetof(ScreenGrid,chars)`
pub(crate) const SCREEN_CHARS: usize = 8;
/// `offsetof(ScreenGrid,mouse_enabled)`
pub(crate) const SCREEN_MOUSE: usize = 59;
/// `offsetof(win_T,w_p_spell)`
pub(crate) const WIN_SPELL: usize = 1036;
/// `offsetof(win_T,w_p_fcs)`
pub(crate) const WIN_FILLCHARS: usize = 1184;
/// `offsetof(win_T,w_p_winhl)`
pub(crate) const WIN_HIGHLIGHTS: usize = 1168;
/// `offsetof(win_T,w_p_scl)`
pub(crate) const WIN_SIGNCOLUMN: usize = 1144;
/// `offsetof(win_T,w_hl_needs_update)`
pub(crate) const WIN_HIGHLIGHT_UPDATE: usize = 100;
/// `offsetof(WinConfig,noautocmd)`
pub(crate) const CONFIG_NOAUTOCMD: usize = 468;
/// `sizeof(((WinConfig *)0)->border_hl_ids)`
pub(crate) const CONFIG_BORDER_HL_SIZE: usize = 32;
/// `kFloatRelativeCursor`
pub(crate) const RELATIVE_CURSOR: i32 = 2;
/// `kFloatRelativeMouse`
pub(crate) const RELATIVE_MOUSE: i32 = 3;
/// `kFloatRelativeEditor`
pub(crate) const RELATIVE_EDITOR: i32 = 0;
/// `offsetof(buf_T,b_prev)`
pub(crate) const BUFFER_PREV: usize = 128;
/// `offsetof(WinInfo,wi_opt.wo_diff)`
pub(crate) const INFO_DIFF: usize = 72;
/// `offsetof(WinInfo,wi_mark)`
pub(crate) const INFO_MARK: usize = 8;
/// `CMOD_HIDE`
pub(crate) const HIDE_FLAG: i32 = 32;
/// `kOptJopFlagView`
pub(crate) const JUMP_VIEW: u32 = 2;
/// `offsetof(buf_T,b_p_bt)`
pub(crate) const BUFFER_BUFTYPE: usize = 10152;
/// `offsetof(WinInfo,wi_fold_manual)`
pub(crate) const INFO_MANUAL: usize = 1696;
/// `offsetof(WinInfo,wi_changelistidx)`
pub(crate) const INFO_CHANGE: usize = 1728;
/// `offsetof(win_T,w_fold_manual)`
pub(crate) const WINDOW_MANUAL: usize = 664;
/// `offsetof(win_T,w_foldinvalid)`
pub(crate) const WINDOW_FOLDINVALID: usize = 665;
/// `offsetof(win_T,w_folds)`
pub(crate) const WINDOW_FOLDS: usize = 640;
/// `sizeof(WinInfo)`
pub(crate) const INFO_SIZE: usize = 1736;
/// `EVENT_BUFADD`
pub(crate) const EVENT_BUFADD: i32 = 0;
/// `EVENT_BUFDELETE`
pub(crate) const EVENT_BUFDELETE: i32 = 2;
/// `offsetof(buf_T,file_id)`
pub(crate) const BUFFER_FILE_ID: usize = 192;
/// `offsetof(buf_T,file_id_valid)`
pub(crate) const BUFFER_FILE_ID_VALID: usize = 184;
/// `offsetof(buf_T,b_p_fixeol)`
pub(crate) const BUFFER_FIXEOL: usize = 10384;
/// `EVENT_BUFFILEPRE`
pub(crate) const EVENT_FILEPRE: i32 = 5;
/// `EVENT_BUFFILEPOST`
pub(crate) const EVENT_FILEPOST: i32 = 4;
/// `offsetof(buf_T,changedtick_di.di_key)`
pub(crate) const BUFFER_TICK_KEY: usize = 233;
/// `offsetof(buf_T,b_p_fenc)`
pub(crate) const CLEANUP_B_P_FENC: usize = 10400;
/// `offsetof(buf_T,b_p_ff)`
pub(crate) const CLEANUP_B_P_FF: usize = 10408;
/// `offsetof(buf_T,b_p_bh)`
pub(crate) const CLEANUP_B_P_BH: usize = 10144;
/// `offsetof(buf_T,b_p_def)`
pub(crate) const CLEANUP_B_P_DEF: usize = 10456;
/// `offsetof(buf_T,b_p_inc)`
pub(crate) const CLEANUP_B_P_INC: usize = 10464;
/// `offsetof(buf_T,b_p_inex)`
pub(crate) const CLEANUP_B_P_INEX: usize = 10472;
/// `offsetof(buf_T,b_p_inde)`
pub(crate) const CLEANUP_B_P_INDE: usize = 10488;
/// `offsetof(buf_T,b_p_indk)`
pub(crate) const CLEANUP_B_P_INDK: usize = 10504;
/// `offsetof(buf_T,b_p_fp)`
pub(crate) const CLEANUP_B_P_FP: usize = 10512;
/// `offsetof(buf_T,b_p_fex)`
pub(crate) const CLEANUP_B_P_FEX: usize = 10520;
/// `offsetof(buf_T,b_p_kp)`
pub(crate) const CLEANUP_B_P_KP: usize = 10536;
/// `offsetof(buf_T,b_p_mps)`
pub(crate) const CLEANUP_B_P_MPS: usize = 10568;
/// `offsetof(buf_T,b_p_fo)`
pub(crate) const CLEANUP_B_P_FO: usize = 10424;
/// `offsetof(buf_T,b_p_flp)`
pub(crate) const CLEANUP_B_P_FLP: usize = 10432;
/// `offsetof(buf_T,b_p_isk)`
pub(crate) const CLEANUP_B_P_ISK: usize = 10448;
/// `offsetof(buf_T,b_p_vsts)`
pub(crate) const CLEANUP_B_P_VSTS: usize = 10752;
/// `offsetof(buf_T,b_p_vsts_nopaste)`
pub(crate) const CLEANUP_B_P_VSTS_NOPASTE: usize = 10768;
/// `offsetof(buf_T,b_p_vsts_array)`
pub(crate) const CLEANUP_B_P_VSTS_ARRAY: usize = 10760;
/// `offsetof(buf_T,b_p_vts)`
pub(crate) const CLEANUP_B_P_VTS: usize = 10776;
/// `offsetof(buf_T,b_p_vts_array)`
pub(crate) const CLEANUP_B_P_VTS_ARRAY: usize = 10784;
/// `offsetof(buf_T,b_p_keymap)`
pub(crate) const CLEANUP_B_P_KEYMAP: usize = 10792;
/// `offsetof(buf_T,b_kmap_ga)`
pub(crate) const CLEANUP_B_KMAP_GA: usize = 7864;
/// `offsetof(buf_T,b_p_com)`
pub(crate) const CLEANUP_B_P_COM: usize = 10224;
/// `offsetof(buf_T,b_p_cms)`
pub(crate) const CLEANUP_B_P_CMS: usize = 10232;
/// `offsetof(buf_T,b_p_nf)`
pub(crate) const CLEANUP_B_P_NF: usize = 10592;
/// `offsetof(buf_T,b_p_syn)`
pub(crate) const CLEANUP_B_P_SYN: usize = 10688;
/// `offsetof(buf_T,b_s.b_syn_isk)`
pub(crate) const CLEANUP_B_S_B_SYN_ISK: usize = 12424;
/// `offsetof(buf_T,b_s.b_p_spc)`
pub(crate) const CLEANUP_B_S_B_P_SPC: usize = 12344;
/// `offsetof(buf_T,b_s.b_p_spf)`
pub(crate) const CLEANUP_B_S_B_P_SPF: usize = 12360;
/// `offsetof(buf_T,b_s.b_cap_prog)`
pub(crate) const CLEANUP_B_S_B_CAP_PROG: usize = 12352;
/// `offsetof(buf_T,b_s.b_p_spl)`
pub(crate) const CLEANUP_B_S_B_P_SPL: usize = 12368;
/// `offsetof(buf_T,b_s.b_p_spo)`
pub(crate) const CLEANUP_B_S_B_P_SPO: usize = 12376;
/// `offsetof(buf_T,b_p_ft)`
pub(crate) const CLEANUP_B_P_FT: usize = 10416;
/// `offsetof(buf_T,b_p_cink)`
pub(crate) const CLEANUP_B_P_CINK: usize = 10200;
/// `offsetof(buf_T,b_p_cino)`
pub(crate) const CLEANUP_B_P_CINO: usize = 10192;
/// `offsetof(buf_T,b_p_lop)`
pub(crate) const CLEANUP_B_P_LOP: usize = 10552;
/// `offsetof(buf_T,b_p_cinsd)`
pub(crate) const CLEANUP_B_P_CINSD: usize = 10216;
/// `offsetof(buf_T,b_p_cinw)`
pub(crate) const CLEANUP_B_P_CINW: usize = 10208;
/// `offsetof(buf_T,b_p_cot)`
pub(crate) const CLEANUP_B_P_COT: usize = 10240;
/// `offsetof(buf_T,b_p_cpt)`
pub(crate) const CLEANUP_B_P_CPT: usize = 10256;
/// `offsetof(buf_T,b_p_cfu)`
pub(crate) const CLEANUP_B_P_CFU: usize = 10280;
/// `offsetof(buf_T,b_cfu_cb)`
pub(crate) const CLEANUP_B_CFU_CB: usize = 10288;
/// `offsetof(buf_T,b_p_ofu)`
pub(crate) const CLEANUP_B_P_OFU: usize = 10304;
/// `offsetof(buf_T,b_ofu_cb)`
pub(crate) const CLEANUP_B_OFU_CB: usize = 10312;
/// `offsetof(buf_T,b_p_tsrfu)`
pub(crate) const CLEANUP_B_P_TSRFU: usize = 10904;
/// `offsetof(buf_T,b_tsrfu_cb)`
pub(crate) const CLEANUP_B_TSRFU_CB: usize = 10912;
/// `offsetof(buf_T,b_p_cpt_cb)`
pub(crate) const CLEANUP_B_P_CPT_CB: usize = 10264;
/// `offsetof(buf_T,b_p_cpt_count)`
pub(crate) const CLEANUP_B_P_CPT_COUNT: usize = 10272;
/// `offsetof(buf_T,b_p_gefm)`
pub(crate) const CLEANUP_B_P_GEFM: usize = 10800;
/// `offsetof(buf_T,b_p_gp)`
pub(crate) const CLEANUP_B_P_GP: usize = 10808;
/// `offsetof(buf_T,b_p_mp)`
pub(crate) const CLEANUP_B_P_MP: usize = 10816;
/// `offsetof(buf_T,b_p_efm)`
pub(crate) const CLEANUP_B_P_EFM: usize = 10824;
/// `offsetof(buf_T,b_p_ep)`
pub(crate) const CLEANUP_B_P_EP: usize = 10832;
/// `offsetof(buf_T,b_p_path)`
pub(crate) const CLEANUP_B_P_PATH: usize = 10840;
/// `offsetof(buf_T,b_p_tags)`
pub(crate) const CLEANUP_B_P_TAGS: usize = 10856;
/// `offsetof(buf_T,b_p_tc)`
pub(crate) const CLEANUP_B_P_TC: usize = 10864;
/// `offsetof(buf_T,b_p_tfu)`
pub(crate) const CLEANUP_B_P_TFU: usize = 10328;
/// `offsetof(buf_T,b_tfu_cb)`
pub(crate) const CLEANUP_B_TFU_CB: usize = 10336;
/// `offsetof(buf_T,b_p_ffu)`
pub(crate) const CLEANUP_B_P_FFU: usize = 10352;
/// `offsetof(buf_T,b_ffu_cb)`
pub(crate) const CLEANUP_B_FFU_CB: usize = 10360;
/// `offsetof(buf_T,b_p_dict)`
pub(crate) const CLEANUP_B_P_DICT: usize = 10880;
/// `offsetof(buf_T,b_p_dia)`
pub(crate) const CLEANUP_B_P_DIA: usize = 10888;
/// `offsetof(buf_T,b_p_tsr)`
pub(crate) const CLEANUP_B_P_TSR: usize = 10896;
/// `offsetof(buf_T,b_p_qe)`
pub(crate) const CLEANUP_B_P_QE: usize = 10608;
/// `offsetof(buf_T,b_p_ac)`
pub(crate) const CLEANUP_B_P_AC: usize = 10104;
/// `offsetof(buf_T,b_p_fs)`
pub(crate) const CLEANUP_B_P_FS: usize = 10532;
/// `offsetof(buf_T,b_p_ul)`
pub(crate) const CLEANUP_B_P_UL: usize = 10928;
/// `offsetof(buf_T,b_p_lw)`
pub(crate) const CLEANUP_B_P_LW: usize = 10944;
/// `offsetof(buf_T,b_p_bkc)`
pub(crate) const CLEANUP_B_P_BKC: usize = 10120;
/// `offsetof(buf_T,b_p_menc)`
pub(crate) const CLEANUP_B_P_MENC: usize = 10560;
/// `offsetof(buf_T,b_s.b_langp)`
pub(crate) const BUFFER_LANGUAGES: usize = 12056;
/// `offsetof(buf_T,b_ucmds)`
pub(crate) const BUFFER_USER_COMMANDS: usize = 7680;
/// `offsetof(buf_T,b_p_channel)`
pub(crate) const BUFFER_CHANNEL: usize = 10176;
/// `DOBUF_WIPE`
pub(crate) const WIPE_ACTION: i32 = 4;
/// `offsetof(buf_T,b_p_ml)`
pub(crate) const BUFFER_MODELINE: usize = 10576;
/// `offsetof(sctx_T,sc_sid)`
pub(crate) const CONTEXT_ID: usize = 0;
/// `offsetof(sctx_T,sc_seq)`
pub(crate) const CONTEXT_SEQUENCE: usize = 4;
/// `offsetof(sctx_T,sc_lnum)`
pub(crate) const CONTEXT_LINE: usize = 8;
/// `SID_MODELINE`
pub(crate) const MODELINE_SID: i32 = -1;
/// `OPT_MODELINE|OPT_LOCAL`
pub(crate) const MODELINE_SET_FLAGS: i32 = 6;
/// `NODE_OTHER`
pub(crate) const NODE_OTHER: i32 = 2;
/// `NODE_WRITABLE`
pub(crate) const NODE_WRITABLE: i32 = 1;
/// `offsetof(regmatch_T,regprog)`
pub(crate) const MATCH_PROGRAM: usize = 0;
/// `offsetof(regmatch_T,rm_ic)`
pub(crate) const MATCH_IGNORE_CASE: usize = 172;
/// `GETF_ALT`
pub(crate) const GETFILE_ALT: i32 = 2;
/// `GETF_SWITCH`
pub(crate) const GETFILE_SWITCH: i32 = 4;
/// `GETF_SETMARK`
pub(crate) const GETFILE_SETMARK: i32 = 1;
/// `kOptSwbFlagSplit`
pub(crate) const SWITCHBUF_SPLIT: u32 = 4;
/// `EVENT_BUFUNLOAD`
pub(crate) const EVENT_BUFUNLOAD: i32 = 15;
/// `EVENT_BUFWIPEOUT`
pub(crate) const EVENT_BUFWIPEOUT: i32 = 18;
/// `BF_READERR`
pub(crate) const READ_ERROR_FLAG: i32 = 64;
/// `offsetof(buf_T,b_prompt_text)`
pub(crate) const BUFFER_PROMPT_TEXT: usize = 11176;
/// `offsetof(buf_T,b_prompt_callback)`
pub(crate) const BUFFER_PROMPT_CALLBACK: usize = 11184;
/// `offsetof(buf_T,b_prompt_interrupt)`
pub(crate) const BUFFER_PROMPT_INTERRUPT: usize = 11200;
/// `offsetof(buf_T,b_last_insert)`
pub(crate) const BUFFER_LAST_INSERT: usize = 1504;
/// `offsetof(buf_T,b_last_change)`
pub(crate) const BUFFER_LAST_CHANGE: usize = 1544;
/// `offsetof(buf_T,b_prompt_start)`
pub(crate) const BUFFER_PROMPT_START: usize = 11224;
/// `offsetof(buf_T,b_namedm)`
pub(crate) const BUFFER_NAMED_MARKS: usize = 384;
/// `offsetof(buf_T,b_wininfo.capacity)`
pub(crate) const BUFFER_INFOS_CAPACITY: usize = 296;
/// `sizeof(fmark_T)`
pub(crate) const FMARK_SIZE: usize = 40;
/// `offsetof(fmark_T,additional_data)`
pub(crate) const FMARK_ADDITIONAL: usize = 32;
/// `NMARKS`
pub(crate) const NAMED_MARKS_COUNT: usize = 26;
/// `sizeof(((buf_T *)0)->b_changelist)`
pub(crate) const CHANGE_MARKS_BYTES: usize = 4000;
/// `DO_NOT_FREE_CNT`
pub(crate) const DICT_KEEP_THRESHOLD: i32 = 1073741823;
/// `CMOD_KEEPALT`
pub(crate) const KEEP_ALT_FLAG: i32 = 256;
/// `offsetof(alist_T,al_ga.ga_len)`
pub(crate) const ARGUMENT_COUNT: usize = 0;
/// `offsetof(win_T,w_arg_idx_invalid)`
pub(crate) const ARGUMENT_INVALID: usize = 788;
/// `offsetof(buf_T,b_did_filetype)`
pub(crate) const BUFFER_DID_FILETYPE: usize = 7742;
/// `offsetof(buf_T,b_kmap_state)`
pub(crate) const BUFFER_KEYMAP_STATE: usize = 7856;
/// `offsetof(win_T,w_topline_was_set)`
pub(crate) const WINDOW_TOPLINE_WAS_SET: usize = 368;
/// `offsetof(synblock_T,b_p_spl)`
pub(crate) const SYNTAX_SPELL_LANGUAGE: usize = 1104;
/// `EVENT_BUFWINENTER`
pub(crate) const EVENT_BUFWINENTER: i32 = 16;
/// `DOBUF_DEL`
pub(crate) const DELETE_BUFFER_ACTION: i32 = 3;
/// `DOBUF_GOTO`
pub(crate) const GOTO_BUFFER_ACTION: i32 = 0;
/// `SEA_NONE`
pub(crate) const SWAP_NONE: i32 = 0;
/// `SEA_RECOVER`
pub(crate) const SWAP_RECOVER: i32 = 3;
/// `SEA_DIALOG`
pub(crate) const SWAP_DIALOG: i32 = 1;
/// `BLN_CURBUF|BLN_LISTED`
pub(crate) const CURRENT_LISTED_FLAGS: i32 = 3;
/// `offsetof(exarg_T,cmdidx)`
pub(crate) const EX_COMMAND_ID: usize = 64;
/// `offsetof(exarg_T,cmd)`
pub(crate) const EX_COMMAND_NAME: usize = 40;
/// `offsetof(exarg_T,forceit)`
pub(crate) const EX_COMMAND_FORCE: usize = 76;
/// `DOBUF_SPLIT`
pub(crate) const SPLIT_BUFFER_ACTION: i32 = 1;
/// `DOBUF_SKIPHELP`
pub(crate) const SKIP_HELP_FLAG: i32 = 4;
/// `DOBUF_CURRENT`
pub(crate) const BUFFER_CURRENT_START: i32 = 0;
/// `DOBUF_FIRST`
pub(crate) const BUFFER_FIRST_START: i32 = 1;
/// `FORWARD`
pub(crate) const BUFFER_FORWARD: i32 = 1;
/// `DOBUF_UNLOAD`
pub(crate) const UNLOAD_BUFFER_ACTION: i32 = 2;
/// `offsetof(buf_T,b_last_changedtick_pum)`
pub(crate) const BUFFER_LAST_POPUP_TICK: usize = 264;
/// `offsetof(memfile_T,mf_dirty)`
pub(crate) const MEMFILE_DIRTY: usize = 172;
/// `BF_NEVERLOADED`
pub(crate) const BUFFER_NEVERLOADED_FLAG: i32 = 4;
/// `VALID_TOPLINE`
pub(crate) const BUFFER_VALID_TOPLINE: i32 = 128;
/// `READ_NEW`
pub(crate) const BUFFER_READ_NEW: i32 = 1;
/// `READ_FIFO`
pub(crate) const BUFFER_READ_FIFO: i32 = 64;
/// `READ_STDIN`
pub(crate) const BUFFER_READ_STDIN: i32 = 4;
/// `READ_NOWINENTER`
pub(crate) const BUFFER_READ_NOWINENTER: i32 = 128;
/// `BF_WRITE_MASK`
pub(crate) const BUFFER_WRITE_MASK: i32 = 88;
/// `EVENT_FILEAPPENDCMD`
pub(crate) const EVENT_FILEAPPENDCMD: i32 = 48;
/// `EVENT_FILEAPPENDPRE`
pub(crate) const EVENT_FILEAPPENDPRE: i32 = 50;
/// `EVENT_FILTERWRITEPRE`
pub(crate) const EVENT_FILTERWRITEPRE: i32 = 65;
/// `EVENT_BUFWRITECMD`
pub(crate) const EVENT_BUFWRITECMD: i32 = 20;
/// `EVENT_BUFWRITEPRE`
pub(crate) const EVENT_BUFWRITEPRE: i32 = 22;
/// `EVENT_FILEWRITECMD`
pub(crate) const EVENT_FILEWRITECMD: i32 = 59;
/// `EVENT_FILEWRITEPRE`
pub(crate) const EVENT_FILEWRITEPRE: i32 = 61;
/// `EVENT_FILEAPPENDPOST`
pub(crate) const EVENT_FILEAPPENDPOST: i32 = 49;
/// `EVENT_FILTERWRITEPOST`
pub(crate) const EVENT_FILTERWRITEPOST: i32 = 64;
/// `EVENT_BUFWRITEPOST`
pub(crate) const EVENT_BUFWRITEPOST: i32 = 21;
/// `EVENT_FILEWRITEPOST`
pub(crate) const EVENT_FILEWRITEPOST: i32 = 60;
/// `offsetof(buf_T,b_bufvar)`
pub(crate) const BUFFER_SCOPE_VARIABLE: usize = 11136;
/// `offsetof(buf_T,b_u_synced)`
pub(crate) const BUFFER_UNDO_SYNCED: usize = 7780;
/// `offsetof(buf_T,b_s.b_keywtab)`
pub(crate) const BUFFER_KEYWORDS: usize = 11264;
/// `offsetof(buf_T,b_s.b_keywtab_ic)`
pub(crate) const BUFFER_KEYWORDS_IGNORE_CASE: usize = 11560;
/// `offsetof(buf_T,b_prompt_append_new_line)`
pub(crate) const BUFFER_PROMPT_APPEND: usize = 11216;
/// `offsetof(buf_T,update_channels.items)`
pub(crate) const BUFFER_UPDATE_CHANNELS_ITEMS: usize = 12672;
/// `offsetof(buf_T,update_channels.size)`
pub(crate) const BUFFER_UPDATE_CHANNELS_SIZE: usize = 12656;
/// `offsetof(buf_T,update_channels.capacity)`
pub(crate) const BUFFER_UPDATE_CHANNELS_CAPACITY: usize = 12664;
/// `offsetof(buf_T,update_callbacks.items)`
pub(crate) const BUFFER_UPDATE_CALLBACKS_ITEMS: usize = 12696;
/// `offsetof(buf_T,update_callbacks.size)`
pub(crate) const BUFFER_UPDATE_CALLBACKS_SIZE: usize = 12680;
/// `offsetof(buf_T,update_callbacks.capacity)`
pub(crate) const BUFFER_UPDATE_CALLBACKS_CAPACITY: usize = 12688;
/// `sizeof(buf_T)`
pub(crate) const BUFFER_OBJECT_SIZE: usize = 12752;
/// `BLN_NEW`
pub(crate) const NEW_BUFFER_FLAG: i32 = 8;
/// `BLN_CURBUF`
pub(crate) const CURRENT_BUFFER_CREATION_FLAG: i32 = 1;
/// `BLN_LISTED`
pub(crate) const LISTED_BUFFER_CREATION_FLAG: i32 = 2;
/// `BLN_NOOPT`
pub(crate) const NO_OPTIONS_CREATION_FLAG: i32 = 16;
/// `BLN_NOCURWIN`
pub(crate) const NO_WINDOW_CREATION_FLAG: i32 = 128;
/// `BCO_ENTER`
pub(crate) const COPY_OPTIONS_ENTER_FLAG: i32 = 1;
/// `BCO_ALWAYS`
pub(crate) const COPY_OPTIONS_ALWAYS_FLAG: i32 = 2;
/// `EVENT_BUFNEW`
pub(crate) const EVENT_BUFNEW: i32 = 9;
/// `kCallbackNone`
pub(crate) const CALLBACK_NONE_KIND: i32 = 0;
/// `EVENT_BUFWINLEAVE`
pub(crate) const EVENT_BUFWINLEAVE: i32 = 17;
/// `EVENT_BUFHIDDEN`
pub(crate) const EVENT_BUFHIDDEN: i32 = 6;
/// `STL_IN_TITLE`
pub(crate) const STATUSLINE_IN_TITLE: i32 = 2;
/// `STL_IN_ICON`
pub(crate) const STATUSLINE_IN_ICON: i32 = 1;
/// `offsetof(exarg_T,addr_count)`
pub(crate) const EX_ADDRESS_COUNT: usize = 80;
/// `offsetof(exarg_T,line2)`
pub(crate) const EX_LAST_LINE: usize = 88;
/// `CMD_unhide`
pub(crate) const UNHIDE_COMMAND: i32 = 496;
/// `CMD_sunhide`
pub(crate) const SPLIT_UNHIDE_COMMAND: i32 = 438;
/// `kOptJopFlagClean`
pub(crate) const JUMP_CLEAN_FLAG: u32 = 4;
/// `BF_NOTEDITED`
pub(crate) const BUFFER_NOTEDITED_FLAG: i32 = 8;
/// `offsetof(exarg_T,arg)`
pub(crate) const EX_ARGUMENT: usize = 0;
/// `MAXPATHL`
pub(crate) const LIST_NAME_CAPACITY: usize = 4096;
/// `DOBUF_LAST`
pub(crate) const BUFFER_LAST_START: i32 = 2;
/// `DOBUF_MOD`
pub(crate) const BUFFER_MODIFIED_START: i32 = 3;
/// `sizeof(xfmark_T)`
pub(crate) const EXTENDED_MARK_SIZE: usize = 48;
/// `offsetof(xfmark_T,fmark.fnum)`
pub(crate) const EXTENDED_MARK_NUMBER: usize = 12;
/// `BUF_DIFF_FILTER`
pub(crate) const COMPLETION_DIFF_FILTER: i32 = 8192;
/// `WILD_HOME_REPLACE`
pub(crate) const COMPLETION_HOME_REPLACE: i32 = 2;
/// `WILD_BUFLASTUSED`
pub(crate) const COMPLETION_LAST_USED: i32 = 4096;
/// `FUZZY_SCORE_NONE`
pub(crate) const COMPLETION_FUZZY_NONE: i32 = -2147483648;
/// `kOptBkcFlagYes`
pub(crate) const BACKUPCOPY_YES: u32 = 1;
/// `kOptBkcFlagAuto`
pub(crate) const BACKUPCOPY_AUTO: u32 = 2;
/// `kOptBkcFlagBreaksymlink`
pub(crate) const BACKUPCOPY_BREAK_SYMLINK: u32 = 8;
/// `kOptBkcFlagBreakhardlink`
pub(crate) const BACKUPCOPY_BREAK_HARDLINK: u32 = 16;
/// `offsetof(FileInfo,stat.st_uid)`
pub(crate) const FILE_INFO_UID: usize = 24;
/// `offsetof(FileInfo,stat.st_gid)`
pub(crate) const FILE_INFO_GID: usize = 32;
/// `offsetof(FileInfo,stat.st_mode)`
pub(crate) const FILE_INFO_MODE: usize = 8;
/// `offsetof(FileInfo,stat.st_atim.tv_sec)`
pub(crate) const FILE_INFO_ACCESS_SECONDS: usize = 96;
/// `offsetof(exarg_T,force_enc)`
pub(crate) const WRITE_EX_FORCE_ENCODING: usize = 148;
/// `offsetof(exarg_T,force_bin)`
pub(crate) const WRITE_EX_FORCE_BINARY: usize = 132;
/// `WRITEBUFSIZE`
pub(crate) const WRITE_BUFFER_SIZE: i32 = 256 * 1024;
/// `FORCE_BIN`
pub(crate) const WRITE_FORCE_BINARY: i32 = 1;
/// `ICONV_MULT`
pub(crate) const WRITE_ICONV_MULTIPLIER: usize = 8;
/// `EOL_UNIX`
pub(crate) const WRITE_EOL_UNIX: i32 = 0;
/// `EOL_DOS`
pub(crate) const WRITE_EOL_DOS: i32 = 1;
/// `EOL_MAC`
pub(crate) const WRITE_EOL_MAC: i32 = 2;
/// `O_WRONLY`
pub(crate) const WRITE_OPEN_BASE: i32 = 1;
/// `SHM_OVER`
pub(crate) const SHORTMESS_OVERWRITE_FLAG: i32 = 111;
/// `SHM_WRITE`
pub(crate) const SHORTMESS_WRITE_FLAG: i32 = 87;
/// `SHM_WRI`
pub(crate) const SHORTMESS_ABBREVIATION_FLAG: i32 = 119;
/// `offsetof(frame_T,fr_prev)`
pub(crate) const FRAME_PREV: usize = 40;
/// `offsetof(win_T,w_grid_alloc.handle)`
pub(crate) const GRID_HANDLE: usize = 10320;
/// `offsetof(win_T,w_viewport_invalid)`
pub(crate) const WIN_VIEWPORT_INVALID: usize = 564;
/// `offsetof(win_T,w_empty_rows)`
pub(crate) const WIN_EMPTY_ROWS: usize = 612;
/// `offsetof(win_T,w_p_fcs_chars.eob)`
pub(crate) const WIN_FILL_EOB: usize = 348;
/// `offsetof(win_T,w_redr_border)`
pub(crate) const WIN_BORDER_REDRAW: usize = 701;
/// `NO_LOCAL_UNDOLEVEL`
pub(crate) const NO_LOCAL_UNDO: i64 = -123456;
/// `KEYMAP_INIT`
pub(crate) const KEYMAP_INIT_FLAG: i16 = 1;
/// `offsetof(win_T,w_config.height)`
pub(crate) const WIN_CONFIG_HEIGHT: usize = 10436;
/// `offsetof(win_T,w_config.width)`
pub(crate) const WIN_CONFIG_WIDTH: usize = 10440;
/// `offsetof(win_T,w_width_request)`
pub(crate) const WIN_WIDTH_REQUEST: usize = 512;
/// `offsetof(win_T,w_height_request)`
pub(crate) const WIN_HEIGHT_REQUEST: usize = 508;
/// `offsetof(win_T, w_next)`
pub(crate) const WIN_NEXT: usize = 112;
/// `offsetof(win_T, handle)`
pub(crate) const WIN_HANDLE: usize = 0;
/// `offsetof(win_T, w_buffer)`
pub(crate) const WIN_BUFFER: usize = 8;
/// `offsetof(win_T, w_config.hide)`
pub(crate) const WIN_HIDE: usize = 10894;
/// `offsetof(win_T, w_config.focusable)`
pub(crate) const WIN_FOCUSABLE: usize = 10473;
/// `offsetof(win_T, w_floating)`
pub(crate) const WIN_FLOATING: usize = 10417;
/// `offsetof(win_T, w_p_pvw)`
pub(crate) const WIN_PREVIEW: usize = 996;
/// `offsetof(win_T, w_llist_ref)`
pub(crate) const WIN_LLIST: usize = 10936;
/// `offsetof(win_T, w_vars)`
pub(crate) const WIN_VARS: usize = 4152;
/// `offsetof(win_T, w_height)`
pub(crate) const WIN_HEIGHT: usize = 420;
/// `offsetof(win_T, w_width)`
pub(crate) const WIN_WIDTH: usize = 444;
/// `offsetof(win_T, w_view_height)`
pub(crate) const WIN_VIEW_HEIGHT: usize = 500;
/// `offsetof(win_T, w_view_width)`
pub(crate) const WIN_VIEW_WIDTH: usize = 504;
/// `offsetof(win_T, w_status_height)`
pub(crate) const WIN_STATUS_HEIGHT: usize = 432;
/// `offsetof(win_T, w_winbar_height)`
pub(crate) const WIN_BAR_HEIGHT: usize = 436;
/// `offsetof(win_T, w_winrow)`
pub(crate) const WIN_ROW: usize = 416;
/// `offsetof(win_T, w_wincol)`
pub(crate) const WIN_COL: usize = 440;
/// `offsetof(win_T, w_topline)`
pub(crate) const WIN_TOPLINE: usize = 364;
/// `offsetof(win_T, w_botline)`
pub(crate) const WIN_BOTLINE: usize = 608;
/// `offsetof(win_T, w_leftcol)`
pub(crate) const WIN_LEFTCOL: usize = 384;
/// `offsetof(win_T, w_skipcol)`
pub(crate) const WIN_SKIPCOL: usize = 388;
/// `offsetof(win_T, w_topfill)`
pub(crate) const WIN_TOPFILL: usize = 372;
/// `offsetof(win_T, w_curswant)`
pub(crate) const WIN_CURSWANT: usize = 148;
/// `offsetof(win_T, w_set_curswant)`
pub(crate) const WIN_SET_CURSWANT: usize = 152;
/// `offsetof(win_T, w_wcol)`
pub(crate) const WIN_WCOL: usize = 604;
/// `offsetof(win_T, w_wrow)`
pub(crate) const WIN_WROW: usize = 600;
/// `offsetof(tabpage_T, tp_next)`
pub(crate) const TAB_NEXT: usize = 8;
/// `offsetof(tabpage_T, tp_curwin)`
pub(crate) const TAB_CURRENT: usize = 24;
/// `offsetof(tabpage_T, tp_firstwin)`
pub(crate) const TAB_FIRST: usize = 40;
/// `offsetof(tabpage_T, tp_prevwin)`
pub(crate) const TAB_PREV: usize = 32;
/// `offsetof(tabpage_T, tp_vars)`
pub(crate) const TAB_VARS: usize = 216;
/// `offsetof(tabpage_T, tp_topframe)`
pub(crate) const TAB_FRAME: usize = 16;
/// `offsetof(buf_T, b_fnum)`
pub(crate) const BUF_NUMBER: usize = 0;
/// `offsetof(buf_T, b_ml.ml_line_count)`
pub(crate) const BUF_LINES: usize = 8;
/// `offsetof(frame_T, fr_layout)`
pub(crate) const FRAME_LAYOUT: usize = 0;
/// `offsetof(frame_T, fr_win)`
pub(crate) const FRAME_WIN: usize = 56;
/// `offsetof(frame_T, fr_child)`
pub(crate) const FRAME_CHILD: usize = 48;
/// `offsetof(frame_T, fr_next)`
pub(crate) const FRAME_NEXT: usize = 32;
/// `offsetof(win_T,w_localdir)`
pub(crate) const WIN_LOCALDIR: usize = 792;
/// `offsetof(tabpage_T,tp_localdir)`
pub(crate) const TAB_LOCALDIR: usize = 224;
/// `offsetof(buf_T,b_sfname)`
pub(crate) const BUF_SFNAME: usize = 168;
/// `offsetof(buf_T,b_fname)`
pub(crate) const BUF_FNAME: usize = 176;
/// `offsetof(win_T,w_redr_status)`
pub(crate) const WIN_REDR_STATUS: usize = 700;
/// `MAXPATHL`
pub(crate) const PATH_SIZE: usize = 4096;
/// `offsetof(win_T,w_frame)`
pub(crate) const WIN_FRAME: usize = 128;
/// `offsetof(win_T,w_prev)`
pub(crate) const WIN_PREV: usize = 104;
/// `offsetof(win_T,w_p_wfh)`
pub(crate) const WIN_FIXHEIGHT: usize = 988;
/// `offsetof(win_T,w_p_wfb)`
pub(crate) const WIN_FIXBUF: usize = 984;
/// `offsetof(win_T,w_vsep_width)`
pub(crate) const WIN_VSEP: usize = 452;
/// `offsetof(win_T,w_hsep_height)`
pub(crate) const WIN_HSEP: usize = 448;
/// `offsetof(frame_T,fr_parent)`
pub(crate) const FRAME_PARENT: usize = 24;
/// `offsetof(frame_T,fr_height)`
pub(crate) const FRAME_HEIGHT: usize = 12;
/// `offsetof(frame_T,fr_width)`
pub(crate) const FRAME_WIDTH: usize = 4;
/// `offsetof(win_T,w_p_wbr)`
pub(crate) const WIN_LOCALBAR: usize = 1088;
/// `offsetof(win_T,w_status_click_defs)`
pub(crate) const WIN_STATUS_CLICK: usize = 10944;
/// `offsetof(win_T,w_status_click_defs_size)`
pub(crate) const WIN_STATUS_CLICK_SIZE: usize = 10952;
/// `offsetof(win_T,w_winbar_click_defs)`
pub(crate) const WIN_BAR_CLICK: usize = 10960;
/// `offsetof(win_T,w_winbar_click_defs_size)`
pub(crate) const WIN_BAR_CLICK_SIZE: usize = 10968;
/// `UPD_NOT_VALID`
pub(crate) const UPDATE_INVALID: i32 = 40;
/// `offsetof(win_T,w_valid)`
pub(crate) const WIN_VALID: usize = 540;
/// `offsetof(win_T,w_winrow_off)`
pub(crate) const WIN_ROW_OFFSET: usize = 492;
/// `offsetof(win_T,w_p_fdc)`
pub(crate) const WIN_FOLDCOLUMN: usize = 832;
/// `offsetof(win_T,w_p_scb)`
pub(crate) const WIN_SCROLLBIND: usize = 1096;
/// `offsetof(win_T,w_lines_valid)`
pub(crate) const WIN_LINES_VALID: usize = 620;
/// `offsetof(win_T,w_border_adj)`
pub(crate) const WIN_BORDER_ADJ: usize = 516;
/// `offsetof(win_T,w_wincol_off)`
pub(crate) const WIN_COL_OFFSET: usize = 496;
/// `offsetof(win_T,w_p_scr)`
pub(crate) const WIN_SCROLL: usize = 1024;
/// `offsetof(buf_T,terminal)`
pub(crate) const BUF_TERMINAL: usize = 12480;
/// `offsetof(win_T,w_p_cole)`
pub(crate) const WIN_CONCEAL: usize = 1128;
/// `offsetof(win_T,w_grid_alloc)`
pub(crate) const WIN_GRID: usize = 10320;
/// `offsetof(buf_T,b_prompt_insert)`
pub(crate) const BUF_PROMPT_INSERT: usize = 11220;
/// `offsetof(win_T,w_alist)`
pub(crate) const WIN_ALIST: usize = 776;
/// `offsetof(win_T,w_arg_idx)`
pub(crate) const WIN_ARG_INDEX: usize = 784;
/// `WSP_VERT`
pub(crate) const SPLIT_VERTICAL: i32 = 2;
/// `offsetof(buf_T,b_nwindows)`
pub(crate) const BUF_WINDOWS: usize = 136;
/// `offsetof(win_T,w_llist_ref)`
pub(crate) const WIN_LLIST_REF: usize = 10936;
/// `offsetof(buf_T,b_p_bl)`
pub(crate) const BUF_LISTED: usize = 10172;
/// `offsetof(win_T,w_locked)`
pub(crate) const WIN_LOCKED: usize = 120;
/// `kOptSwbFlagUseopen`
pub(crate) const SWITCHBUF_USEOPEN: u32 = 1;
/// `kOptSwbFlagUsetab`
pub(crate) const SWITCHBUF_USETAB: u32 = 2;
/// `offsetof(buf_T,b_locked)`
pub(crate) const BUFFER_LOCKED: usize = 144;
/// `CMD_SIZE`
pub(crate) const COMMAND_SIZE: i32 = crate::EX_COMMAND_COUNT;
/// `sizeof(WinConfig)`
pub(crate) const CONFIG_SIZE: usize = 480;
/// `offsetof(WinConfig,_cmdline_offset)`
pub(crate) const CONFIG_CMDLINE_OFFSET: usize = 472;
/// `offsetof(win_T,w_winvar)`
pub(crate) const WIN_WINVAR: usize = 4128;
/// `offsetof(tabpage_T,tp_winvar)`
pub(crate) const TAB_WINVAR: usize = 192;
/// `offsetof(tabpage_T,handle)`
pub(crate) const TAB_HANDLE: usize = 0;
/// `offsetof(tabpage_T,tp_diff_invalid)`
pub(crate) const TAB_DIFF_INVALID: usize = 160;
/// `offsetof(win_T,w_scbind_pos)`
pub(crate) const WIN_SCBIND_POS: usize = 4120;
/// `offsetof(win_T,w_config)`
pub(crate) const WIN_CONFIG: usize = 10424;
/// `offsetof(win_T,w_ns_hl)`
pub(crate) const WIN_NS_HL: usize = 24;
/// `offsetof(win_T,w_p_so)`
pub(crate) const WIN_SCROLLOFF: usize = 1160;
/// `offsetof(win_T,w_p_crb)`
pub(crate) const WIN_CURSORBIND: usize = 1136;
/// `offsetof(win_T,w_onebuf_opt)`
pub(crate) const WIN_ONEBUF_OPTIONS: usize = 808;
/// `offsetof(win_T,w_lines)`
pub(crate) const WIN_LINES: usize = 624;
/// `offsetof(win_T,w_statuscol_click_defs)`
pub(crate) const WIN_STATUSCOL_CLICK: usize = 10976;
/// `offsetof(win_T,w_statuscol_click_defs_size)`
pub(crate) const WIN_STATUSCOL_CLICK_SIZE: usize = 10984;
/// `offsetof(buf_T,b_next)`
pub(crate) const BUFFER_NEXT: usize = 120;
/// `offsetof(buf_T,b_wininfo.size)`
pub(crate) const BUFFER_INFOS_SIZE: usize = 288;
/// `offsetof(buf_T,b_wininfo.items)`
pub(crate) const BUFFER_INFOS_ITEMS: usize = 304;
/// `0x01`
pub(crate) const ENTER_UNDO: i32 = 1;
/// `EVENT_WINNEW`
pub(crate) const EVENT_WINNEW: i32 = 141;
/// `offsetof(WinConfig,width)`
pub(crate) const CONFIG_WIDTH: usize = 16;
/// `offsetof(WinConfig,height)`
pub(crate) const CONFIG_HEIGHT: usize = 12;
/// `offsetof(WinConfig,mouse)`
pub(crate) const CONFIG_MOUSE: usize = 50;
/// `offsetof(win_T,w_redr_type)`
pub(crate) const WIN_REDRAW_TYPE: usize = 684;
/// `offsetof(win_T,w_p_diff)`
pub(crate) const WIN_DIFF: usize = 824;
/// `offsetof(WinConfig,row)`
pub(crate) const CONFIG_ROW: usize = 24;
/// `offsetof(WinConfig,col)`
pub(crate) const CONFIG_COL: usize = 32;
/// `offsetof(WinConfig,anchor)`
pub(crate) const CONFIG_ANCHOR: usize = 40;
/// `offsetof(WinConfig,hide)`
pub(crate) const CONFIG_HIDE: usize = 470;
/// `offsetof(win_T,w_grid)`
pub(crate) const WIN_GRIDVIEW: usize = 10304;
/// `offsetof(win_T,w_p_stl)`
pub(crate) const WIN_STATUSLINE: usize = 1080;
/// `offsetof(win_T,w_p_nu)`
pub(crate) const WIN_NUMBER: usize = 952;
/// `offsetof(win_T,w_p_rnu)`
pub(crate) const WIN_RELATIVENUMBER: usize = 956;
/// `offsetof(win_T,w_p_cul)`
pub(crate) const WIN_CURSORLINE: usize = 1044;
/// `offsetof(win_T,w_p_cuc)`
pub(crate) const WIN_CURSORCOLUMN: usize = 1040;
/// `offsetof(win_T,w_p_list)`
pub(crate) const WIN_LIST: usize = 948;
/// `offsetof(win_T,w_p_stc)`
pub(crate) const WIN_STATUSCOLUMN: usize = 1072;
/// `offsetof(win_T,w_float_is_info)`
pub(crate) const WIN_FLOAT_INFO: usize = 10418;
/// `offsetof(win_T,w_p_wrap)`
pub(crate) const WIN_WRAP: usize = 1108;
/// `offsetof(WinConfig,border)`
pub(crate) const CONFIG_BORDER: usize = 64;
/// `offsetof(WinConfig,border_hl_ids)`
pub(crate) const CONFIG_BORDER_HL: usize = 324;
/// `offsetof(WinConfig,border_chars)`
pub(crate) const CONFIG_BORDER_CHARS: usize = 66;
/// `sizeof(((WinConfig *)0)->border_chars[0])`
pub(crate) const CONFIG_BORDER_CHAR_SIZE: usize = 32;
/// `offsetof(buf_T,b_ml.ml_mfp)`
pub(crate) const BUFFER_MEMFILE: usize = 16;
/// `offsetof(buf_T,b_p_bh)`
pub(crate) const BUFFER_HIDDEN: usize = 10144;
/// `offsetof(fmark_T,mark)`
pub(crate) const FMARK_POSITION: usize = 0;
/// `offsetof(win_T,w_p_fdl)`
pub(crate) const WINDOW_FOLDLEVEL: usize = 872;
/// `offsetof(buf_T,b_flags)`
pub(crate) const BUFFER_FLAGS: usize = 140;
/// `offsetof(buf_T,b_last_used)`
pub(crate) const BUFFER_LAST_USED: usize = 376;
/// `BF_DUMMY`
pub(crate) const DUMMY_BUFFER_FLAG: i32 = 128;
/// `offsetof(buf_T,b_saving)`
pub(crate) const BUFFER_SAVING: usize = 272;
/// `offsetof(buf_T,b_ml.ml_flags)`
pub(crate) const BUFFER_MLFLAGS: usize = 40;
/// `offsetof(buf_T,b_p_eof)`
pub(crate) const BUFFER_EOF: usize = 10376;
/// `offsetof(buf_T,b_start_eof)`
pub(crate) const BUFFER_START_EOF: usize = 11104;
/// `offsetof(buf_T,b_p_eol)`
pub(crate) const BUFFER_EOL: usize = 10380;
/// `offsetof(buf_T,b_start_eol)`
pub(crate) const BUFFER_START_EOL: usize = 11108;
/// `offsetof(buf_T,b_p_bomb)`
pub(crate) const BUFFER_BOM: usize = 10140;
/// `offsetof(buf_T,b_start_bomb)`
pub(crate) const BUFFER_START_BOM: usize = 11132;
/// `ML_EMPTY`
pub(crate) const EMPTY_ML_FLAG: i32 = 1;
/// `offsetof(buf_T,b_p_bin)`
pub(crate) const BUFFER_BINARY: usize = 10136;
/// `offsetof(buf_T,b_no_eol_lnum)`
pub(crate) const BUFFER_NOEOL_LINE: usize = 11100;
/// `offsetof(buf_T,b_vars)`
pub(crate) const BUFFER_VARS: usize = 11160;
/// `offsetof(buf_T,changedtick_di.di_tv)`
pub(crate) const BUFFER_TICK_VALUE: usize = 216;
/// `offsetof(buf_T,b_p_bt)`
pub(crate) const CLEANUP_B_P_BT: usize = 10152;
/// `offsetof(buf_T,b_p_sua)`
pub(crate) const CLEANUP_B_P_SUA: usize = 10664;
/// `offsetof(buf_T,b_p_ar)`
pub(crate) const CLEANUP_B_P_AR: usize = 10848;
/// `offsetof(buf_T,b_start_fenc)`
pub(crate) const BUFFER_START_ENCODING: usize = 11120;
/// `offsetof(buf_T,b_mtime_read)`
pub(crate) const READ_MTIME: usize = 344;
/// `offsetof(buf_T,b_mtime_read_ns)`
pub(crate) const READ_MTIME_NS: usize = 352;
/// `kOptSwbFlagVsplit`
pub(crate) const SWITCHBUF_VSPLIT: u32 = 16;
/// `kOptSwbFlagNewtab`
pub(crate) const SWITCHBUF_NEWTAB: u32 = 8;
/// `offsetof(buf_T,additional_data)`
pub(crate) const BUFFER_ADDITIONAL: usize = 12488;
/// `offsetof(buf_T,b_last_cursor)`
pub(crate) const BUFFER_LAST_CURSOR: usize = 1464;
/// `offsetof(buf_T,b_changelist)`
pub(crate) const BUFFER_CHANGE_MARKS: usize = 1584;
/// `offsetof(buf_T,b_changelistlen)`
pub(crate) const BUFFER_CHANGE_COUNT: usize = 5584;
/// `offsetof(buf_T,b_help)`
pub(crate) const BUFFER_HELP: usize = 11170;
/// `offsetof(buf_T,b_p_ft)`
pub(crate) const BUFFER_FILETYPE: usize = 10416;
/// `SEA_QUIT`
pub(crate) const SWAP_QUIT: i32 = 2;
/// `DOBUF_FORCEIT`
pub(crate) const FORCE_BUFFER_FLAG: i32 = 1;
/// `BLN_DUMMY`
pub(crate) const DUMMY_CREATION_FLAGS: i32 = 4;
/// `offsetof(buf_T,b_p_ro)`
pub(crate) const BUFFER_READONLY: usize = 10616;
/// `offsetof(buf_T,b_modified_was_set)`
pub(crate) const BUFFER_MODIFIED_SET: usize = 7741;
/// `offsetof(buf_T,b_last_changedtick)`
pub(crate) const BUFFER_LAST_TICK: usize = 248;
/// `offsetof(buf_T,b_last_changedtick_i)`
pub(crate) const BUFFER_LAST_INSERT_TICK: usize = 256;
/// `BF_CHECK_RO`
pub(crate) const BUFFER_CHECK_READONLY_FLAG: i32 = 2;
/// `MF_DIRTY_YES`
pub(crate) const MEMFILE_DIRTY_YES: i32 = 1;
/// `MF_DIRTY_YES_NOSYNC`
pub(crate) const MEMFILE_DIRTY_NOSYNC: i32 = 2;
/// `READ_NOFILE`
pub(crate) const BUFFER_READ_NOFILE: i32 = 256;
/// `CMOD_LOCKMARKS`
pub(crate) const LOCK_MARKS_FLAG: i32 = 2048;
/// `BF_NEW`
pub(crate) const BUFFER_NEW_FLAG: i32 = 16;
/// `offsetof(buf_T,b_op_start)`
pub(crate) const BUFFER_OPERATION_START: usize = 7704;
/// `offsetof(buf_T,b_op_end)`
pub(crate) const BUFFER_OPERATION_END: usize = 7728;
/// `offsetof(buf_T,b_changed)`
pub(crate) const BUFFER_CHANGED_FLAG: usize = 208;
/// `offsetof(buf_T,b_p_initialized)`
pub(crate) const BUFFER_OPTIONS_INITIALIZED: usize = 7888;
/// `BLN_DUMMY`
pub(crate) const DUMMY_BUFFER_CREATION_FLAG: i32 = 4;
/// `offsetof(win_T,w_virtcol)`
pub(crate) const WINDOW_VIRTUAL_COLUMN: usize = 596;
/// `offsetof(buf_T,b_p_ma)`
pub(crate) const BUFFER_MODIFIABLE: usize = 10584;
/// `offsetof(FileInfo,stat.st_mtim.tv_sec)`
pub(crate) const FILE_INFO_MODIFIED_SECONDS: usize = 112;
/// `offsetof(buf_T,b_p_udf)`
pub(crate) const BUFFER_UNDOFILE: usize = 10936;
/// `offsetof(buf_T,b_mtime)`
pub(crate) const BUFFER_MODIFIED_SECONDS: usize = 328;
/// `offsetof(buf_T,b_mtime_ns)`
pub(crate) const BUFFER_MODIFIED_NANOSECONDS: usize = 336;
/// `WEE_TRIGGER_ENTER_AUTOCMDS`
pub(crate) const ENTER_AUTOCMD: i32 = 8;
/// `WEE_TRIGGER_LEAVE_AUTOCMDS`
pub(crate) const LEAVE_AUTOCMD: i32 = 16;

/// `win_T` jumplist layout (formerly `MarkHost::win_jump*` fields).
pub(crate) const WIN_JUMPLIST: usize = 4184;
pub(crate) const WIN_JUMPLIST_LEN: usize = 8984;
pub(crate) const WIN_JUMPLIST_IDX: usize = 8988;
