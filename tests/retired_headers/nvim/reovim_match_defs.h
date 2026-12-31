#pragma once
#include "nvim/buffer_defs.h"
#include "nvim/reovim_highlight_core_defs.h"
#include "nvim/reovim_regex_defs.h"
#ifndef REOVIM_FWD_MEMLINE_HOST
#define REOVIM_FWD_MEMLINE_HOST
typedef struct ReovimMemlineHost ReovimMemlineHost;
extern const ReovimMemlineHost reovim_memline_host;
#endif
#include "nvim/reovim_screen_defs.h"
#include "nvim/reovim_ex_setting_defs.h"
#include "nvim/reovim_value_defs.h"
#include "nvim/reovim_cursor_builtin_defs.h"
#include "nvim/reovim_ex_service_defs.h"
typedef struct ReovimMatchHost {
 const ReovimAllocationHost *allocation;const ReovimRegexHost *regex;
 const ReovimHighlightGroupBoundaryHost *groups;const ReovimHighlightCoreHost *highlight;
 const ReovimMemlineHost *memline;const ReovimScreenHost *screen;
 const ReovimExSettingHost *settings;const ReovimValueHost *values;
 void **current_window;size_t offsets[10];const int *called_error;bool *interrupted;
 const OptInt *redraw_time;const int *first_line,*last_line;int *cursor_line;
 const char *const *compatibility;int search_attr,cursor_attr,redraw_some,redraw_valid;
 bool (*folding)(void *,int);const char *const *error_texts;
 const ReovimWindowHost *windows;const ReovimCursorBuiltinHost *evaluator_cursor;
 const ReovimExServiceHost *services;char *conceal_scratch;const char *trailing_error;
} ReovimMatchHost;
extern const ReovimMatchHost reovim_match_host;
void reovim_match_ex_match(exarg_T *eap,const ReovimMatchHost *host);
void reovim_match_f_matchdelete(typval_T *argvars,typval_T *rettv,const ReovimMatchHost *host);
void reovim_match_f_matcharg(typval_T *argvars,typval_T *rettv,const ReovimMatchHost *host);
void reovim_match_f_matchaddpos(typval_T *argvars,typval_T *rettv,const ReovimMatchHost *host);
void reovim_match_f_matchadd(typval_T *argvars,typval_T *rettv,const ReovimMatchHost *host);
void reovim_match_f_setmatches(typval_T *argvars,typval_T *rettv,const ReovimMatchHost *host);
void reovim_match_f_getmatches(typval_T *argvars,typval_T *rettv,const ReovimMatchHost *host);
void reovim_match_f_clearmatches(typval_T *argvars,typval_T *rettv,const ReovimMatchHost *host);
int reovim_match_matchadd_dict_arg(typval_T *tv,const char **conceal_char,win_T **win,const ReovimMatchHost *host);
void reovim_match_get_search_match_hl(win_T *wp,match_T *search_hl,colnr_T col,int *char_attr,const ReovimMatchHost *host);
bool reovim_match_get_prevcol_hl_flag(win_T *wp,match_T *search_hl,colnr_T curcol,const ReovimMatchHost *host);
int reovim_match_update_search_hl(win_T *wp,linenr_T lnum,colnr_T col,char **line,match_T *search_hl,int *has_match_conc,int *match_conc,bool lcs_eol_todo,bool *on_last_col,bool *search_attr_from_match,const ReovimMatchHost *host);
bool reovim_match_prepare_search_hl_line(win_T *wp,linenr_T lnum,colnr_T mincol,char **line,match_T *search_hl,int *search_attr,bool *search_attr_from_match,const ReovimMatchHost *host);
void reovim_match_check_cur_search_hl(win_T *wp,match_T *shl,const ReovimMatchHost *host);
void reovim_match_prepare_search_hl(win_T *wp,match_T *search_hl,linenr_T lnum,const ReovimMatchHost *host);
void reovim_match_next_search_hl(win_T *win,match_T *search_hl,match_T *shl,linenr_T lnum,colnr_T mincol,matchitem_T *cur,const ReovimMatchHost *host);
int reovim_match_next_search_hl_pos(match_T *shl,linenr_T lnum,matchitem_T *match,colnr_T mincol,const ReovimMatchHost *host);
void reovim_match_init_search_hl(win_T *wp,match_T *search_hl,const ReovimMatchHost *host);
matchitem_T * reovim_match_get_match(win_T *wp,int id,const ReovimMatchHost *host);
void reovim_match_clear_matches(win_T *wp,const ReovimMatchHost *host);
int reovim_match_match_delete(win_T *wp,int id,bool perr,const ReovimMatchHost *host);
int reovim_match_match_add(win_T *wp,const char *const grp,const char *const pat,int prio,int id,list_T *pos_list,const char *const conceal_char,const ReovimMatchHost *host);
