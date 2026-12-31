#pragma once
#include "nvim/message_defs.h"
typedef struct ReovimAllocationHost ReovimAllocationHost;
extern const ReovimAllocationHost reovim_allocation_host;
typedef struct ReovimKeyHost ReovimKeyHost;
extern const ReovimKeyHost reovim_key_host;
typedef struct ReovimArrayHost ReovimArrayHost;
extern const ReovimArrayHost reovim_array_host;
#include "nvim/reovim_text_defs.h"
typedef struct ReovimOptionHost ReovimOptionHost;
extern const ReovimOptionHost reovim_option_host;
typedef struct ReovimUiHost ReovimUiHost;
extern const ReovimUiHost reovim_ui_host;
#include <utf8proc.h>
#include <stdio.h>
#include "nvim/runtime_defs.h"
typedef struct ReovimVarRuntimeHost ReovimVarRuntimeHost;
extern const ReovimVarRuntimeHost reovim_var_runtime_host;
#include "nvim/reovim_format_defs.h"
typedef struct ReovimExPendingHost ReovimExPendingHost;
extern const ReovimExPendingHost reovim_ex_pending_host;
typedef struct ReovimScreenHost ReovimScreenHost;
extern const ReovimScreenHost reovim_screen_host;
typedef struct ReovimMbyteHost ReovimMbyteHost;
extern const ReovimMbyteHost reovim_mbyte_host;
typedef struct ReovimPromptInputHost ReovimPromptInputHost;
extern const ReovimPromptInputHost reovim_prompt_input_host;
typedef struct ReovimGridHost ReovimGridHost;
extern const ReovimGridHost reovim_grid_host;
typedef struct ReovimHighlightGroupBoundaryHost ReovimHighlightGroupBoundaryHost;
extern const ReovimHighlightGroupBoundaryHost reovim_highlight_group_boundary_host;
typedef struct ReovimCompositorHost ReovimCompositorHost;
typedef struct ReovimRegisterHost ReovimRegisterHost;
extern const ReovimRegisterHost reovim_register_host;
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimValueControlHost ReovimValueControlHost;
extern const ReovimValueControlHost reovim_value_control_host;
struct msgchunk_S;
typedef struct ReovimMessageCoreHost {
 const struct ReovimMouseJumpHost *jump_owner;
 const ReovimAllocationHost *allocation;
 MessageHistoryEntry **first,**last,**temporary;
 int *length;int *maximum;bool *clear_temporary;
 bool *history_off;int *silent;const char **kind;bool *append;bool *history_added;
 struct msgchunk_S **scroll_last;int *scroll_clear;
 const ReovimKeyHost *keys;const ReovimArrayHost *arrays;char *special_buffer;char *unescape_buffer;
 const char **trigger;int *redirection_column;const char *const *verbose_file;const char **previous_verbose_kind;
 const char *const *verbose_kind;bool *skip_verbose;int *scroll;int *command_row;int *message_row;
 const ReovimTextHost *text;const ReovimOptionHost *options;bool  (*breaks)(int,int,int *);
 const int *arabic,*bidi;const unsigned *display_flags;unsigned uhex_mask;
 bool *interrupt;int *column;const int *columns;bool *clear_command,*mode_displayed;
 const ReovimUiHost *ui;int highlights[2];
 Array **chunks;garray_T *last_chunk;sattr_T *last_attribute;int *last_highlight;
 bool *skip_flush;bool *overwrite;MsgID *message_id;int64_t *next_id;bool *showmode_clear;
 int *scrolled;const OptInt *command_height;bool *scrolled_ignore;
 bool *wait_return,*did_any;const bool *embedded,*headless;const ScreenGrid *default_grid;
 bool *command_drawn,*file_info;
 bool *redirect_off;FILE *const *redirect_file;const int *redirect_register;const bool *redirect_variable;garray_T *const *capture;
 FILE **verbose_stream;bool *verbose_opened;
 const ReovimRegisterHost *registers;const ReovimEvaluatorHost *evaluator;const ReovimValueControlHost *value_control;Callback *print_callback;
 const bool *silent_mode;const OptInt *verbose_level;const bool *information;FILE *const *standard_out,*const *standard_error;bool *did_out;
 const ReovimGridHost *grids;const ReovimCompositorHost *compositor;GridView *view;
 int *position,*position_flushed,*scrolled_flushed,*scroll_discount;
 const int *rows;int *state;
 bool *redraw_command;const bool *command_rightleft;bool *did_scroll;
 const unsigned *redraw_flags;
 const ReovimHighlightGroupBoundaryHost *groups;
 bool *did_wait;const bool *redrawing_command;int *more;const bool *no_more;int *lines_left;
 const bool *exmode;bool *quit_more;char **confirm_buttons;
 const int *ruler_column;unsigned shell_bell;
 char **kept;bool *kept_more;int *kept_highlight;
 const ReovimPromptInputHost *prompt_input;bool *pager_entered;int *confirm_used;bool *skip_redraw;
 MultiQueue *const *resize_events;
 bool *need_clear;const bool *exiting;bool *error_displayed;const int *error_silent;const bool *assert_fails,*testing;int command_mode;
 const ReovimMbyteHost *mbyte;int *multihl;int *message_entered;
 const ReovimScreenHost *screen;int *message_flags;int *message_wait;int *global_busy;const bool *need_timestamps;int  (*check_timestamps)(int);
 int ignored_keys[12];const struct ReovimQuitHost *sleep_host;
 bool *do_redraw;char **last_source;int *last_source_line;
 const garray_T *source_stack;bool *source_recursive;
 const ReovimExPendingHost *pending;const int *error_off,*error_skip;const char *const *debug_option;
 int *called_error;bool *severe_error;int *did_error;char **assert_message;long *assert_line;char **assert_context;
 const bool *error_no_redirect;
 int *exit_value;bool *command_silent;const int *error_bell;bool *nowait;int error_highlight;
 regmatch_T *filter_match;const bool *filter_force;const ReovimVarRuntimeHost *vars;const ReovimFormatHost *formatter;
 int *progress_target;char *const *messages_option;const char *invalid_argument;
 char **confirm_text;int warning_index,warning_highlight;
 char *io_buffer;size_t io_capacity;char *error_buffer,*multiline_buffer;size_t multiline_capacity;
 char *line_buffer;const OptInt *report;
} ReovimMessageCoreHost;
extern const ReovimMessageCoreHost reovim_message_core_host;
extern char reovim_mb_unescape_buffer[6];
extern const ReovimUiHost reovim_ui_host;
void reovim_hl_msg_free(HlMessage,const ReovimMessageCoreHost *);
void reovim_msg_hist_add(const char *,int,int,const ReovimMessageCoreHost *);
void reovim_msg_hist_add_multihl(HlMessage,bool,MessageData *,const ReovimMessageCoreHost *);
void reovim_msg_hist_free_msg(MessageHistoryEntry *,const ReovimMessageCoreHost *);
void reovim_msg_hist_clear(int,const ReovimMessageCoreHost *);
void reovim_msg_hist_clear_temp(const ReovimMessageCoreHost *);
void reovim_store_sb_text(const char **,const char *,int,int *,int,const ReovimMessageCoreHost *);
void reovim_may_clear_sb_text(const ReovimMessageCoreHost *);
void reovim_sb_text_start_cmdline(const ReovimMessageCoreHost *);
void reovim_sb_text_restart_cmdline(const ReovimMessageCoreHost *);
void reovim_sb_text_end_cmdline(const ReovimMessageCoreHost *);
void reovim_clear_sb_text(bool,const ReovimMessageCoreHost *);
struct msgchunk_S *reovim_msg_sb_start(struct msgchunk_S *,const ReovimMessageCoreHost *);
void reovim_msg_sb_eol(const ReovimMessageCoreHost *);

const char *reovim_str2special(const char **,bool,bool,const ReovimMessageCoreHost *);
char *reovim_str2special_save(const char *,bool,bool,const ReovimMessageCoreHost *);
char *reovim_str2special_arena(const char *,bool,bool,Arena *,const ReovimMessageCoreHost *);
void reovim_str2specialbuf(const char *,char *,size_t,const ReovimMessageCoreHost *);

void reovim_msg_ext_set_kind(const char *,const ReovimMessageCoreHost *);
void reovim_msg_ext_set_append(bool,const ReovimMessageCoreHost *);
void reovim_msg_ext_set_trigger(const char *,const ReovimMessageCoreHost *);
void reovim_verbose_enter(const ReovimMessageCoreHost *);
void reovim_verbose_leave(const ReovimMessageCoreHost *);
void reovim_verbose_enter_scroll(const ReovimMessageCoreHost *);
void reovim_verbose_leave_scroll(const ReovimMessageCoreHost *);

void reovim_msg_puts(const char *,const ReovimMessageCoreHost *);
void reovim_msg_puts_hl(const char *,int,bool,const ReovimMessageCoreHost *);
void reovim_msg_puts_title(const char *,const ReovimMessageCoreHost *);
void reovim_msg_putchar(int,const ReovimMessageCoreHost *);
void reovim_msg_putchar_hl(int,int,const ReovimMessageCoreHost *);
void reovim_msg_outnum(int,const ReovimMessageCoreHost *);
int reovim_msg_outtrans(const char *,int,bool,const ReovimMessageCoreHost *);
int reovim_msg_outtrans_len(const char *,int,int,bool,const ReovimMessageCoreHost *);
const char *reovim_msg_outtrans_one(const char *,int,bool,const ReovimMessageCoreHost *);
int reovim_msg_outtrans_special(const char *,bool,int,const ReovimMessageCoreHost *);
void reovim_msg_outtrans_long(const char *,int,const ReovimMessageCoreHost *);

Array *reovim_msg_ext_init_chunks(const ReovimMessageCoreHost *);
void reovim_msg_ext_emit_chunk(const ReovimMessageCoreHost *);
void reovim_msg_ext_ui_flush(const ReovimMessageCoreHost *);
void reovim_msg_ext_flush_showmode(const ReovimMessageCoreHost *);
void reovim_msg_puts_len(const char *,ptrdiff_t,int,bool,const ReovimMessageCoreHost *);
int reovim_msg_use_printf(const ReovimMessageCoreHost *);

int reovim_verbose_open(const ReovimMessageCoreHost *);
void reovim_verbose_stop(const ReovimMessageCoreHost *);
int reovim_redirecting(const ReovimMessageCoreHost *);
void reovim_redir_write(const char *,ptrdiff_t,const ReovimMessageCoreHost *);
void reovim_msg_puts_printf(const char *,ptrdiff_t,const ReovimMessageCoreHost *);

extern const ReovimCompositorHost reovim_compositor_host;
void reovim_ui_ext_msg_set_pos(int,bool,const ReovimMessageCoreHost *);
void reovim_msg_grid_set_pos(int,bool,const ReovimMessageCoreHost *);
bool reovim_msg_use_grid(const ReovimMessageCoreHost *);
void reovim_msg_grid_validate(const ReovimMessageCoreHost *);
void reovim_msg_line_flush(const ReovimMessageCoreHost *);
void reovim_msg_cursor_goto(int,int,const ReovimMessageCoreHost *);
int reovim_msg_scrollsize(const ReovimMessageCoreHost *);
bool reovim_msg_do_throttle(const ReovimMessageCoreHost *);
void reovim_msg_scroll_up(bool,bool,const ReovimMessageCoreHost *);
void reovim_msg_scroll_flush(const ReovimMessageCoreHost *);
void reovim_msg_reset_scroll(const ReovimMessageCoreHost *);
void reovim_msg_ui_refresh(const ReovimMessageCoreHost *);
void reovim_msg_ui_flush(const ReovimMessageCoreHost *);

void reovim_msg_puts_display(const char *,int,int,int,const ReovimMessageCoreHost *);
void reovim_msg_check(const ReovimMessageCoreHost *);

void reovim_msg_clr_eos_force(const ReovimMessageCoreHost *);
void reovim_msg_clr_eos(const ReovimMessageCoreHost *);
void reovim_msg_clr_cmdline(const ReovimMessageCoreHost *);
void reovim_msg_starthere(const ReovimMessageCoreHost *);
void reovim_msg_advance(int,const ReovimMessageCoreHost *);
void reovim_set_keep_msg(const char *,int,const ReovimMessageCoreHost *);
bool reovim_msg_id_exists(int64_t,const ReovimMessageCoreHost *);
struct msgchunk_S *reovim_disp_sb_line(int,struct msgchunk_S *,const ReovimMessageCoreHost *);

bool reovim_do_more_prompt(int,const ReovimMessageCoreHost *);
void reovim_msg_moremsg(bool,const ReovimMessageCoreHost *);

void reovim_msg_start(const ReovimMessageCoreHost *);
bool reovim_msg_end(const ReovimMessageCoreHost *);
void reovim_msg_end_prompt(const ReovimMessageCoreHost *);
bool reovim_messaging(const ReovimMessageCoreHost *);
void reovim_msg_delay(uint64_t,bool,const ReovimMessageCoreHost *);
void reovim_msg_check_for_delay(bool,const ReovimMessageCoreHost *);

void reovim_trunc_string(const char *,char *,int,int,const ReovimMessageCoreHost *);
char *reovim_msg_strtrunc(const char *,int,const ReovimMessageCoreHost *);
char *reovim_msg_may_trunc(bool,char *,const ReovimMessageCoreHost *);
void reovim_msg_multiline(String,int,bool,bool,bool *,const ReovimMessageCoreHost *);
bool reovim_msg_keep(const char *,int,bool,bool,const ReovimMessageCoreHost *);
bool reovim_msg(const char *,int,const ReovimMessageCoreHost *);
int reovim_verb_msg(const char *,const ReovimMessageCoreHost *);
char *reovim_msg_trunc(char *,bool,int,const ReovimMessageCoreHost *);

void reovim_reset_last_sourcing(const ReovimMessageCoreHost *);
void reovim_hit_return_msg(bool,const ReovimMessageCoreHost *);
void reovim_wait_return(int,const ReovimMessageCoreHost *);

bool reovim_other_sourcing_name(const ReovimMessageCoreHost *);
char *reovim_get_emsg_source(const ReovimMessageCoreHost *);
char *reovim_get_emsg_lnum(const ReovimMessageCoreHost *);
void reovim_msg_source(int,const ReovimMessageCoreHost *);

int reovim_emsg_not_now(const ReovimMessageCoreHost *);
bool reovim_emsg_multiline(const char *,const char *,int,bool,const ReovimMessageCoreHost *);
bool reovim_emsg(const char *,const ReovimMessageCoreHost *);
void reovim_iemsg(const char *,const ReovimMessageCoreHost *);
void reovim_msg_semsg_event(void **,const ReovimMessageCoreHost *);
void reovim_msg_semsg_multiline_event(void **,const ReovimMessageCoreHost *);

bool reovim_message_filtered(const char *,const ReovimMessageCoreHost *);
void reovim_inc_msg_scrolled(const ReovimMessageCoreHost *);

HlMessage reovim_format_progress_message(HlMessage,MessageData *,const ReovimMessageCoreHost *);
MsgID reovim_msg_multihl(MsgID,HlMessage,const char *,bool,bool,MessageData *,bool *,const ReovimMessageCoreHost *);
int reovim_messagesopt_changed(const ReovimMessageCoreHost *);
void reovim_ex_messages(exarg_T *,const ReovimMessageCoreHost *);
void reovim_msg_make(const char *,const ReovimMessageCoreHost *);

void reovim_give_warning(const char *,bool,bool,const ReovimMessageCoreHost *);
void reovim_display_confirm_msg(const ReovimMessageCoreHost *);
void reovim_repeat_message(const ReovimMessageCoreHost *);
void reovim_show_sb_text(const ReovimMessageCoreHost *);

int reovim_copy_char(const char *,char *,bool,const ReovimMessageCoreHost *);
char *reovim_console_dialog_alloc(const char *,const char *,bool *,const ReovimMessageCoreHost *);
void reovim_copy_confirm_hotkeys(const char *,int,const bool *,char *,const ReovimMessageCoreHost *);
char *reovim_msg_show_console_dialog(const char *,const char *,int,const ReovimMessageCoreHost *);
int reovim_do_dialog(int,const char *,const char *,const char *,int,const char *,int,const ReovimMessageCoreHost *);
int reovim_vim_dialog_yesno(int,char *,char *,int,const ReovimMessageCoreHost *);
int reovim_vim_dialog_yesnocancel(int,char *,char *,int,const ReovimMessageCoreHost *);
int reovim_vim_dialog_yesnoallcancel(int,char *,char *,int,const ReovimMessageCoreHost *);

void reovim_msg_prt_line(const char *,bool,const ReovimMessageCoreHost *);
void reovim_msg_home_replace(const char *,const ReovimMessageCoreHost *);
void reovim_msg_home_replace_hl(const char *,int,const ReovimMessageCoreHost *);

void reovim_message_format(char *,size_t,const char *,void *,const ReovimMessageCoreHost *);
int reovim_smsg(int,const ReovimMessageCoreHost *);
int reovim_smsg_keep(int,const ReovimMessageCoreHost *);
void reovim_swmsg(bool,const ReovimMessageCoreHost *);
bool reovim_semsg(const ReovimMessageCoreHost *);
bool reovim_semsgv(const ReovimMessageCoreHost *);
bool reovim_semsg_multiline(const char *,const ReovimMessageCoreHost *);
void reovim_siemsg(const ReovimMessageCoreHost *);
void reovim_msg_schedule_semsg(const ReovimMessageCoreHost *);
void reovim_msg_schedule_semsg_multiline(const ReovimMessageCoreHost *);

void reovim_emsg_invreg(int,const ReovimMessageCoreHost *);
void reovim_internal_error(const char *,const ReovimMessageCoreHost *);
void reovim_msgmore(int,const ReovimMessageCoreHost *);
char *reovim_msg_progress(char *,const char *,const char *,int,bool,bool,const ReovimMessageCoreHost *);
void reovim_do_autocmd_progress(MsgID,HlMessage,MessageData *,const ReovimMessageCoreHost *);
