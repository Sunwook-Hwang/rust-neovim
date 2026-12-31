#pragma once
#include "nvim/eval/typval_defs.h"
typedef struct ReovimValueHost ReovimValueHost;
extern const ReovimValueHost reovim_value_host;
typedef struct ReovimMbyteHost ReovimMbyteHost;
extern const ReovimMbyteHost reovim_mbyte_host;
#ifndef REOVIM_FWD_CURSOR_HOST
#define REOVIM_FWD_CURSOR_HOST
typedef struct ReovimCursorHost ReovimCursorHost;
extern const ReovimCursorHost reovim_cursor_host;
#endif
#include "nvim/mark_defs.h"
#include "nvim/api/private/defs.h"
typedef struct ReovimMarkHost {
 const ReovimValueHost * values;
 const ReovimMbyteHost * mbyte;
 const ReovimCursorHost * cursor;
 void * current_buf;
 void * current_win;
 void * current_tab;
 xfmark_T * global_marks;
 fmark_T * scratch_mark;
 fmark_T * move_copy;
 const int * global_busy;
 bool * listcmd_busy;
 const int * command_flags;
 const unsigned * jump_flags;
 size_t win_cursor;
 size_t win_pcmark;
 size_t win_prevmark;
 size_t win_jump;
 size_t win_jump_len;
 size_t win_jump_idx;
 size_t win_tag;
 size_t win_tag_len;
 size_t win_tag_idx;
 size_t win_change_idx;
 size_t win_next;
 size_t win_skipcol;
 size_t win_topline;
 size_t buf_named;
 size_t buf_last_cursor;
 size_t buf_last_insert;
 size_t buf_last_change;
 size_t buf_prompt;
 size_t buf_op_start;
 size_t buf_op_end;
 size_t buf_visual_start;
 size_t buf_visual_end;
 size_t buf_visual_mode;
 size_t buf_number;
 size_t buf_handle;
 size_t buf_lines;
 size_t buf_fullname;
 size_t buf_changes;
 size_t buf_changes_len;
 size_t tab_firstwin;
 void **first_win;
 size_t tag_fnum;
 size_t tag_size;
 Timestamp   (*time)(void);
 void   (*tag_clear)(void *);
 bool   (*paragraph)(int);
 bool   (*sentence)(int);
 
 int   (*name_cmp)(const char *,const char *);
 const char * (*error)(int);
 const void * first_tab;
 pos_T * saved_cursor;
 const int * columns;
 char * name_buffer;
 size_t name_capacity;
 bool * did_title;
 size_t win_buffer;
 size_t win_old_cursor;
 size_t win_old_visual;
 size_t win_topfill;
 size_t buf_qf;
 size_t buf_wininfo_len;
 size_t buf_wininfo_data;
 size_t info_mark;
 size_t tab_next;
 size_t tag_pos;
 size_t ex_arg;
 size_t ex_force;
 int   (*directory)(char *,size_t);
 char * (*shorten)(char *,const char *);
 void   (*row)(int,int,int,pos_T *);
 void   (*ui_error)(int,const char *);
 bool   (*qf_adjust)(void *,void *,int,int,int,int);
} ReovimMarkHost;
extern const ReovimMarkHost reovim_mark_host;
