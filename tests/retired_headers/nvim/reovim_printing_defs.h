#pragma once
#include "nvim/reovim_ex_operation_defs.h"
#include "nvim/reovim_ex_navigation_defs.h"
#include "nvim/reovim_ex_service_defs.h"
#ifndef REOVIM_FWD_HELP_HOST
#define REOVIM_FWD_HELP_HOST
typedef struct ReovimHelpHost ReovimHelpHost;
extern const ReovimHelpHost reovim_help_host;
#endif
typedef struct ReovimPrintingHost {
 const ReovimExRangeHost *range;
 const ReovimExOperationHost *operations;
 const ReovimExNavigationHost *navigation;
 const ReovimHelpHost *help;
 const ReovimExServiceHost *services;
 const size_t *offsets;
 const int *ids;
 bool *silent,*info;
 int *busy;
 bool *need_kind;
 int *need_begin;
 bool *did_out;
 const int *message_col,*scrolled;
 const int64_t *report;
 const bool *key_typed,*interrupted;
 int *substitutions,*sub_lines;
 char *message_buffer;
 size_t message_capacity;
 const int *rows,*columns;
 int64_t *window_height;
 const int *modifier_flags;
 const bool *visual_active;
 pos_T *visual;
 const bool *locale_sort,*ignore_case_sort;
 char *(*cursor_line)(void);
 int (*line_width)(char *);
 int (*indent)(void);
 bool (*set_indent)(int,int);
 void (*check_position)(buf_T *,pos_T *);
 void (*check_cursor)(win_T *);
 void (*changed_above)(void);
 char *(*variable)(VimVarIndex);
 int *append_indent;
 int (*indent_line)(int32_t);
 void (*check_cursor_line)(win_T *);
 void (*append_command)(exarg_T *);
 void (*save_pattern)(int,char *,size_t,int);
 void (*history)(int,const char *,size_t,bool,int);
} ReovimPrintingHost;
extern const ReovimPrintingHost reovim_printing_host;
extern void reovim_print_line_body(int32_t,bool,bool,const ReovimPrintingHost *);
extern void reovim_print_line(int32_t,bool,bool,bool,const ReovimPrintingHost *);
extern int reovim_align_line_length(int *,const ReovimPrintingHost *);
extern bool reovim_sub_message(bool,const ReovimPrintingHost *);
extern void reovim_ex_align(exarg_T *,const ReovimPrintingHost *);
extern void reovim_ex_copy(int32_t,int32_t,int32_t,const ReovimPrintingHost *);
extern void reovim_global_execute(char *,const ReovimPrintingHost *);
extern void reovim_global_execute_one(char *,int32_t,const ReovimPrintingHost *);
extern bool reovim_tag_prepare_preview(bool,const ReovimPrintingHost *);
extern bool reovim_set_swapcommand(char *,int32_t,const ReovimPrintingHost *);
extern void reovim_ex_z(exarg_T *,const ReovimPrintingHost *);
extern int reovim_sort_string_compare(const void *,const void *,const ReovimPrintingHost *);
extern void reovim_ex_change(exarg_T *,const ReovimPrintingHost *);
extern bool reovim_sub_join_lines(exarg_T *,char *,size_t,const char *,const char *,bool,bool,const ReovimPrintingHost *);
