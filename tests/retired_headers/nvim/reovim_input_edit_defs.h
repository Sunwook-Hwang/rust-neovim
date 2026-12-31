#pragma once
#include "nvim/reovim_input_reader_defs.h"
#include "nvim/state_defs.h"
#include "nvim/reovim_mark_defs.h"
#include "nvim/reovim_input_buffer_defs.h"
#include "nvim/reovim_allocation_defs.h"
#include "nvim/reovim_mbyte_defs.h"
#include "nvim/reovim_option_lifecycle_defs.h"
#include "nvim/reovim_quit_defs.h"
#include "nvim/reovim_commandline_defs.h"
#ifndef REOVIM_FWD_STORAGE_CHANGE_HOSTS
#define REOVIM_FWD_STORAGE_CHANGE_HOSTS
typedef struct ReovimStorageChangeHost ReovimStorageChangeHost;
typedef struct ReovimStorageNotifyHost ReovimStorageNotifyHost;
typedef struct ReovimStorageOpenHost ReovimStorageOpenHost;
extern const ReovimStorageChangeHost reovim_storage_change_host;
extern const ReovimStorageNotifyHost reovim_storage_notify_host;
extern const ReovimStorageOpenHost reovim_storage_open_host;
#endif
typedef struct {
 const ReovimInputBufferHost *buffers;const ReovimMbyteHost *mbyte;const uint8_t *byte_lengths;const ReovimAllocationHost *allocation;
 void *stack;const int *offset;String *last;int *skip;bool *cindent;const bool *need_undo;
 size_t prompt_text_offset,prompt_start_offset,byte_limit;int zero_key;
 const ReovimStorageChangeHost *changes;int keycodes[3];
} ReovimEditHost;
extern const ReovimEditHost reovim_edit_host;
void reovim_replace_push(const char *,size_t,const ReovimEditHost *);
void reovim_replace_push_nul(const ReovimEditHost *);
int reovim_replace_pop_if_nul(const ReovimEditHost *);
void reovim_replace_join(int,const ReovimEditHost *);
void reovim_mb_replace_pop_ins(const ReovimEditHost *);
void reovim_replace_pop_ins(const ReovimEditHost *);
void reovim_free_last_insert(const ReovimEditHost *);
String reovim_get_last_insert(const ReovimEditHost *);
char * reovim_get_last_insert_save(const ReovimEditHost *);
void reovim_set_last_insert(int,const ReovimEditHost *);
bool reovim_get_can_cindent(const ReovimEditHost *);
void reovim_set_can_cindent(bool,const ReovimEditHost *);
bool reovim_ins_need_undo_get(const ReovimEditHost *);
char * reovim_buf_prompt_text(const void *,const ReovimEditHost *);
char * reovim_prompt_text(const ReovimEditHost *);
bool reovim_prompt_curpos_editable(const ReovimEditHost *);
void reovim_truncate_spaces(char *,size_t,const ReovimEditHost *);
void reovim_redo_literal(int,const ReovimEditHost *);
int reovim_get_literal(bool,const ReovimEditHost *);

#ifndef REOVIM_FWD_STORAGE_UNDO_HOST
#define REOVIM_FWD_STORAGE_UNDO_HOST
typedef struct ReovimStorageUndoHost ReovimStorageUndoHost;
extern const ReovimStorageUndoHost reovim_storage_undo_host;
#endif
#include "nvim/reovim_input_mapping_defs.h"
typedef unsigned char ReovimInsertRedrawHost;  // address token (batch 24 z1)
typedef unsigned char ReovimInsertUiHost;  // address token (batch 24 z1)
typedef unsigned char ReovimInsertLifecycleHost;  // address token (batch 24 z1)
typedef unsigned char ReovimInsertArrowHost;  // address token (batch 24 z1)
extern const ReovimInsertArrowHost reovim_insert_arrow_host;
void reovim_check_spell_redraw(const ReovimInsertArrowHost *);
void reovim_start_arrow(pos_T *,const ReovimInsertArrowHost *);
void reovim_start_arrow_common(pos_T *,bool,const ReovimInsertArrowHost *);
void reovim_start_arrow_with_change(pos_T *,bool,const ReovimInsertArrowHost *);
int reovim_stop_arrow(const ReovimInsertArrowHost *);
bool reovim_echeck_abbr(int,const ReovimInsertArrowHost *);

#ifndef REOVIM_FWD_STORAGE_CHANGE_HOSTS
#define REOVIM_FWD_STORAGE_CHANGE_HOSTS
typedef struct ReovimStorageChangeHost ReovimStorageChangeHost;
typedef struct ReovimStorageNotifyHost ReovimStorageNotifyHost;
typedef struct ReovimStorageOpenHost ReovimStorageOpenHost;
extern const ReovimStorageChangeHost reovim_storage_change_host;
extern const ReovimStorageNotifyHost reovim_storage_notify_host;
extern const ReovimStorageOpenHost reovim_storage_open_host;
#endif
#ifndef REOVIM_FWD_STORAGE_VIEW_HOST
#define REOVIM_FWD_STORAGE_VIEW_HOST
typedef struct ReovimStorageViewHost ReovimStorageViewHost;
extern const ReovimStorageViewHost reovim_storage_view_host;
#endif
extern const ReovimInsertLifecycleHost reovim_insert_lifecycle_host;
void reovim_stop_insert(pos_T *,int,int,const ReovimInsertLifecycleHost *);
bool reovim_del_char_after_col(int,const ReovimInsertLifecycleHost *);
bool reovim_ins_start_select(int,const ReovimInsertLifecycleHost *);
void reovim_ins_ctrl_o(const ReovimInsertLifecycleHost *);
bool reovim_ins_eol(int,const ReovimInsertLifecycleHost *);

typedef unsigned char ReovimInsertMotionHost;  // address token (batch 24 z1)
typedef unsigned char ReovimInsertMovementHost;  // address token (batch 24 z1)
extern const ReovimInsertMovementHost reovim_insert_movement_host;
void reovim_ins_left(const ReovimInsertMovementHost *);
void reovim_ins_home(int,const ReovimInsertMovementHost *);
void reovim_ins_end(int,const ReovimInsertMovementHost *);
void reovim_ins_s_left(const ReovimInsertMovementHost *);
void reovim_ins_right(const ReovimInsertMovementHost *);
void reovim_ins_s_right(const ReovimInsertMovementHost *);
void reovim_ins_up(bool,const ReovimInsertMovementHost *);
void reovim_ins_down(bool,const ReovimInsertMovementHost *);
void reovim_ins_pageup(const ReovimInsertMovementHost *);
void reovim_ins_pagedown(const ReovimInsertMovementHost *);

#include "nvim/fold_defs.h"
#include "nvim/reovim_text_defs.h"
extern const ReovimInsertMotionHost reovim_insert_motion_host;
void reovim_beginline(int,const ReovimInsertMotionHost *);
int reovim_oneleft(const ReovimInsertMotionHost *);
int reovim_oneright(const ReovimInsertMotionHost *);
void reovim_cursor_up_inner(win_T *,int,bool,const ReovimInsertMotionHost *);
void reovim_cursor_down_inner(win_T *,int,bool,const ReovimInsertMotionHost *);
int reovim_cursor_up(int,bool,const ReovimInsertMotionHost *);
int reovim_cursor_down(int,bool,const ReovimInsertMotionHost *);

#include "nvim/reovim_input_complete_defs.h"
typedef unsigned char ReovimInsertControllerHost;  // address token (batch 24 z1)
extern const ReovimInsertControllerHost reovim_insert_controller_host;
void reovim_insert_do_complete(void *,const ReovimInsertControllerHost *);
void reovim_insert_do_cindent(void *,const ReovimInsertControllerHost *);
void reovim_insert_handle_key_post(void *,const ReovimInsertControllerHost *);
int reovim_ins_apply_autocmds(int,const ReovimInsertControllerHost *);
void reovim_ins_ctrl_hat(const ReovimInsertControllerHost *);
void reovim_ins_ctrl_(const ReovimInsertControllerHost *);
void reovim_ins_insert(int,const ReovimInsertControllerHost *);
void reovim_ins_del(const ReovimInsertControllerHost *);
void reovim_replace_do_bs(int,const ReovimInsertLifecycleHost *);
void reovim_backspace_until_column(int,const ReovimInsertLifecycleHost *);
void reovim_ins_ctrl_g(const ReovimInsertControllerHost *);

#ifndef REOVIM_FWD_DIGRAPH_HOST
#define REOVIM_FWD_DIGRAPH_HOST
typedef struct ReovimDigraphHost ReovimDigraphHost;
extern const ReovimDigraphHost reovim_digraph_host;
#endif
#ifndef REOVIM_FWD_INPUT_BUFFER_HOST
#define REOVIM_FWD_INPUT_BUFFER_HOST
typedef struct ReovimInputBufferHost ReovimInputBufferHost;
extern const ReovimInputBufferHost reovim_input_buffer_host;
#endif
#ifndef REOVIM_FWD_INDENT_EDIT_HOST
#define REOVIM_FWD_INDENT_EDIT_HOST
typedef struct ReovimIndentEditHost ReovimIndentEditHost;
extern const ReovimIndentEditHost reovim_indent_edit_host;
#endif
typedef unsigned char ReovimInsertTextHost;  // address token (batch 24 z1)
extern const ReovimInsertTextHost reovim_insert_text_host;
void reovim_insert_special(int,int,int,const ReovimInsertTextHost *);
int reovim_stuff_inserted(int,int,int,const ReovimInsertTextHost *);
void reovim_ins_ctrl_v(const ReovimInsertTextHost *);
int reovim_ins_digraph(const ReovimInsertTextHost *);
void reovim_insertchar(int,int,int,const ReovimInsertTextHost *);

extern const ReovimInsertUiHost reovim_insert_ui_host;
void reovim_edit_putchar(int,bool,const ReovimInsertUiHost *);
void reovim_edit_unputchar(const ReovimInsertUiHost *);
void reovim_display_dollar(int,const ReovimInsertUiHost *);
void reovim_undisplay_dollar(const ReovimInsertUiHost *);
int reovim_get_nolist_virtcol(const ReovimInsertUiHost *);

typedef unsigned char ReovimInsertEscapeHost;  // address token (batch 24 z1)
extern const ReovimInsertEscapeHost reovim_insert_escape_host;
bool reovim_ins_esc(int *,int,bool,const ReovimInsertEscapeHost *);
char *reovim_do_insert_char_pre(int,const ReovimInsertTextHost *);
void reovim_init_prompt(int,const ReovimInsertTextHost *);
int reovim_ins_copychar(int,const ReovimInsertTextHost *);
int reovim_ins_ctrl_ey(int,const ReovimInsertTextHost *);
void reovim_ins_shift(int,int,const ReovimInsertTextHost *);

#include "nvim/autocmd_defs.h"
extern const ReovimInsertRedrawHost reovim_insert_redraw_host;
void reovim_ins_redraw(bool,const ReovimInsertRedrawHost *);

#include "nvim/reovim_input_register_defs.h"
typedef unsigned char ReovimInsertRegisterHost;  // address token (batch 24 z1)
extern const ReovimInsertRegisterHost reovim_insert_register_host;
void reovim_ins_reg(const ReovimInsertRegisterHost *);

typedef unsigned char ReovimInsertDispatchHost;  // address token (batch 24 z1)
typedef unsigned char ReovimInsertMachineHost;  // address token (batch 24 z1)
extern const ReovimInsertMachineHost reovim_insert_machine_host;
int reovim_insert_execute(VimState *,int,const ReovimInsertMachineHost *);
int reovim_insert_check(VimState *,const ReovimInsertMachineHost *);

typedef unsigned char ReovimInsertStartHost;  // address token (batch 24 z1)
typedef unsigned char ReovimInsertEntryHost;  // address token (batch 24 z1)
extern const ReovimInsertEntryHost reovim_insert_entry_host;
bool reovim_edit(int,bool,int,const ReovimInsertEntryHost *);

extern const ReovimInsertStartHost reovim_insert_start_host;
void reovim_insert_enter(void *,const ReovimInsertStartHost *);

#include "nvim/reovim_prompt_defs.h"
typedef unsigned char ReovimInsertBackspaceHost;  // address token (batch 24 z1)
typedef unsigned char ReovimInsertSpacingHost;  // address token (batch 24 z1)
extern const ReovimInsertDispatchHost reovim_insert_dispatch_host;
int reovim_insert_handle_key(void *,const ReovimInsertDispatchHost *);

extern const ReovimInsertSpacingHost reovim_insert_spacing_host;
bool reovim_ins_tab(const ReovimInsertSpacingHost *);

extern const ReovimInsertBackspaceHost reovim_insert_backspace_host;
bool reovim_ins_bs(int,int,int *,const ReovimInsertBackspaceHost *);
