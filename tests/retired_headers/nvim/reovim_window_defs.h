#pragma once
#include "nvim/eval/typval_defs.h"
typedef struct ReovimValueHost ReovimValueHost;
extern const ReovimValueHost reovim_value_host;
#include "nvim/reovim_text_defs.h"
#include "nvim/reovim_mark_defs.h"
#include "nvim/eval/window.h"
typedef struct ReovimWindowHost {
 const ReovimValueHost * values;
 const struct ReovimMouseHost *mouse;
 void ** current_win;
 void ** first_win;
 void ** last_win;
 void ** prev_win;
 void ** current_tab;
 void ** first_tab;

 void ** current_buf;
 void ** command_win;
 bool * visual_active;
 size_t win_cursor;
 const int * acd;
 pos_T * visual;
 const int * cmdwin_type;
 void ** topframe;

 const int64_t * min_height;

 const int64_t * command_height;

 const int64_t * last_status;
 const int * rows;
 char *const * winbar;
 const int * columns;
 int * cmdline_row;
 bool * redraw_cmdline;
 const int * split_below;
 const int * split_right;
 void ** lastused_tab;


 const int * tab_move_disallowed;
 bool * redraw_tabline;

 const bool * skip_cursor_fix;
 bool * skip_update_topline;
 const int * msg_scrolled;
 const int64_t * tab_max;
 int * restart_edit;
 const bool * mode_displayed;


 bool * diff_scrollbind;

 void ** cmdline_win;

 int64_t * window_option;
 
 const int * equal_always;
 const int * split_modifiers;

 void ** first_buffer;
 void ** cmdwin_old_win;
 int * cmdwin_result;
 const unsigned * switchbuf_flags;
 int * tab_modifier;

 int * redrawing_disabled;

 void ** cmdwin_buffer;



 const bool * autocmd_busy;


 int * message_row;


 const int * ruler;

 char * empty_option;

 int * tag_preview;

 int * postponed_split;


 const int * mouse_row;
 const int * mouse_col;

 size_t buffer_full_name;

 const int * start_of_line;
 





 const bool * readonly_mode;
 const ReovimTextHost * text_host;
 
 int * message_scroll;
 int * message_silent;

 const int * file_ignore_case;

 bool * need_fileinfo;
 

 int * visual_reselect;
 int * swap_action;


 const bool * buffer_interrupt;

 char ** buffer_cpoptions;
 int * no_wait_return;
 const ReovimMarkHost * marks_host;

 int * buffer_no_enter;
 int * buffer_no_leave;
 const bool * message_wait_return;
 

 const int * message_column;


 bool * ex_no_reprint;

} ReovimWindowHost;

extern const ReovimWindowHost reovim_window_host;

int64_t *reovim_window_min_ch(void);

int *reovim_window_frame_lock(void);


bool *reovim_window_command_frame(void);

void reovim_window_delete_tab_handle(void *);

bool *reovim_window_initial_snapshot(void);

int reovim_window_may_open_tab(void);

int *reovim_window_split_lock(void);
int *reovim_window_close_lock(void);
void reovim_window_layout_error(void *,int);

int *reovim_window_last_win_id(void);
void reovim_window_register_window(void *);
void reovim_window_register_tab(void *);

void reovim_window_unregister_window(void *);

void reovim_window_sort_floats(void **items,size_t count);

int *reovim_buffer_free_count(void);

void reovim_buffer_in_use_error(char *name);

void reovim_buffer_init_tick(void *buffer);



int *reovim_buffer_next_number(void);
void reovim_buffer_register(void *buffer,int number);

void reovim_write_event_error(int kind);

void reovim_buffer_check_current(void);

char **reovim_buffer_last_title_value(bool icon);

void reovim_buffer_sort_list(void **buffers,size_t count);

void reovim_buffer_sort_completions(void *matches,size_t count);

void reovim_write_conversion_error_line(char *message,int line);
const char *reovim_write_error_text(int kind);

char *reovim_write_readonly_message(bool cpoption);
void reovim_write_patch_error(int kind);
