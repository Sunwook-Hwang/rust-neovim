#pragma once
#include "nvim/reovim_ex_range_defs.h"
typedef struct ReovimExDisplayHost {
 const ReovimExRangeHost *range;
 const size_t *offsets;
 const int *ids;
 const int *state;
 int insert_mode,command_mode;
 int *restart;
 bool *stop_insert;
 const bool *visual,*preview;
 int *disabled,*lazy,*must_redraw;
 bool *redraw_command;
 const bool *need_title;
 bool *message_output;
 int *message_column;
 bool *wait_return,*exiting;
 void (*append)(void);
 void (*clear_mode)(void);
 void (*validate)(win_T *);
 void (*topline)(win_T *);
 void (*redraw_buffer)(int);
 void (*title)(void);
 void (*status_buffer)(void);
 void (*tabline)(void);
 void (*check_cursor)(win_T *);
 void (*cursor_want)(void);
} ReovimExDisplayHost;
extern const ReovimExDisplayHost reovim_ex_display_host;
extern void reovim_ex_startinsert(exarg_T *,const ReovimExDisplayHost *);
extern void reovim_ex_stopinsert(exarg_T *,const ReovimExDisplayHost *);
extern void reovim_ex_mode(exarg_T *,const ReovimExDisplayHost *);
extern void reovim_ex_redraw(exarg_T *,const ReovimExDisplayHost *);
extern void reovim_ex_redrawstatus(exarg_T *,const ReovimExDisplayHost *);
extern void reovim_ex_redrawtabline(exarg_T *,const ReovimExDisplayHost *);
extern void reovim_update_topline_cursor(const ReovimExDisplayHost *);
extern void reovim_not_exiting(bool,const ReovimExDisplayHost *);
