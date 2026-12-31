#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "nvim/pos_defs.h"
#include "nvim/reovim_spell_navigation_defs.h"
#include "nvim/reovim_spell_wordlist_defs.h"
#include "nvim/reovim_search_path_defs.h"
#ifndef REOVIM_FWD_MOUSE_CLICK_HOST
#define REOVIM_FWD_MOUSE_CLICK_HOST
typedef struct ReovimMouseClickHost ReovimMouseClickHost;
extern const ReovimMouseClickHost reovim_mouse_click_host;
#endif
#include "nvim/reovim_command_boundary_defs.h"
#include "nvim/reovim_input_state_defs.h"
#include "nvim/reovim_message_core_defs.h"
#ifndef REOVIM_FWD_TEXTOBJECT_HOST
#define REOVIM_FWD_TEXTOBJECT_HOST
typedef struct ReovimTextObjectHost ReovimTextObjectHost;
extern const ReovimTextObjectHost reovim_textobject_host;
#endif
#include "nvim/reovim_operators_defs.h"
#include "nvim/state_defs.h"
typedef struct {
  size_t op_type;
  size_t op_regname;
  size_t op_motion_force;
  size_t op_use_reg_one;
  size_t cap_oap;
  size_t cap_retval;
  int *motion_force;
  bool *visual_active;
  void (*beep_flush)(void);
  int *visual_reselect;
  size_t op_inclusive;
  bool *visual_select;
  size_t op_prev_opcount;
  size_t op_prev_count0;
  size_t op_motion_type;
  size_t cap_cmdchar;
  size_t cap_nchar;
  size_t cap_nchar_composing;
  size_t cap_nchar_len;
  size_t cap_opcount;
  size_t cap_count0;
  size_t cap_count1;
  size_t cap_arg;
  size_t buf_visual_mode;
  size_t win_set_curswant;
  size_t win_curswant;
  void **current_oap;
  bool *finish_op;
  int *visual_mode_orig;
  int *visual_mode;
  void **current_buf;
  const int *keys;
  int *mod_mask;
  bool *got_int;
  int *restart_visual_select;
  bool (*cursor_up)(linenr_T, bool);
  size_t cap_searchbuf;
  size_t cap_extra_char;
  size_t op_start;
  size_t buf_line_count;
  const int *fdo_ids;
  const int *cmdwin_type;
  int *cmdwin_result;
  int *restart_edit;
  const bool *arrow_used;
  bool *ins_at_eol;
  int *visual_select_reg;
  bool (*cursor_down)(int, bool);
  size_t buf_last_insert;
  const int *reg_executing;
  bool *may_garbage_collect;
  int *state;
  char * (*cursor_line_ptr)(void);
  colnr_T (*cursor_line_len)(void);
  size_t buf_op_start;
  size_t buf_op_end;
  size_t buf_visual_start;
  size_t buf_visual_end;
  size_t buf_visual_curswant;
  size_t buf_visual_mode_eval;
  bool *redraw_mode;
  const bool *mode_displayed;
  bool *clear_cmdline;
  void **current_win;
  size_t win_cursor;
  pos_T *visual;
  char **selection;
  bool *visual_select_exclu_adj;
  void (*end_visual_mode)(void);
  const ReovimStateHost *input_state;
  const struct ReovimFoldFinishHost *folds;
  const ReovimMessageCoreHost *messages;
  const ReovimCommandBoundaryHost *command_line;
  int *opcount;
  const struct nv_cmd *commands;
  const int16_t *command_index;
  size_t command_count;
  const int *max_linear;
  const int *reg_recording;
  const bool *start_selection_keys;
  const bool *stop_selection_keys;
  bool *did_timestamps;
  bool *exmode;
  const unsigned *foldopen_flags;
  size_t foldopen_all;
  char *showcmd;
  char *saved_showcmd;
  bool *showcmd_visual;
  bool *showcmd_clear;
  char **showbreak;
  char *empty_option;
  size_t win_showbreak;
  size_t win_redraw_status;
  size_t ui_messages;
  const int *showcmd_ignored;
  const int *ex_normal_busy;
  int *no_zero_mapping;
  size_t buf_keyword_table;
  char **scroll_options;
  bool *did_syncbind;
  size_t end_key;
  size_t keypad_end;
  const ReovimOpsHost *ops;
  const ReovimTextObjectHost *objects;
  size_t buf_matchpairs;
  size_t buf_prompt_start;
  size_t buf_ml_flags;
  const int *smarttab;
  size_t buf_expandtab;
  size_t command_key;
  size_t lua_key;
  size_t buf_nwindows;
  char **keywordprg;
  size_t buf_keywordprg;
  bool *tag_at_cursor;
  const ReovimSpellNavigationHost *spell_navigation;
  const ReovimSpellWordListHost *word_list;
  const ReovimSearchPathHost *path_search;
  const ReovimMouseClickHost *mouse_click;
  size_t right_release;
  size_t left_mouse;
  const void *change_events;
  size_t tab_diff_update;
  size_t zero_key;
  size_t keypad_enter;
  size_t buf_iminsert;
  bool *did_cursorhold;
  int *no_undo_sync;
  size_t keypad_home;
} ReovimNormalModeHost;
extern const ReovimNormalModeHost reovim_normal_mode_host;
