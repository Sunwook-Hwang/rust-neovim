#pragma once
#include "nvim/reovim_ex_lookup_defs.h"
#include "nvim/reovim_text_defs.h"
typedef struct {
 const ReovimExLookupHost *lookup;
 const ReovimTextHost *text;
 const size_t *offsets;
 buf_T **first_buffer,**last_buffer,**buffer;
 win_T **window,**first_window;
 tabpage_T **tab,**first_tab;
 size_t (*quickfix_index)(exarg_T *);
 int (*quickfix_valid_index)(exarg_T *);
 size_t (*quickfix_size)(exarg_T *);
 int (*highest_buffer)(void);
 char *(*error)(int);
 const int *ids;
} ReovimExRangeHost;
extern const ReovimExRangeHost reovim_ex_range_host;
extern int reovim_cmd_current_window(const win_T *,const ReovimExRangeHost *);
extern int reovim_cmd_current_tab(const tabpage_T *,const ReovimExRangeHost *);
extern int reovim_cmd_buffer_count(int,int32_t,int,const ReovimExRangeHost *);
extern void reovim_cmd_window_address(const char *,exarg_T *);
extern void reovim_cmd_set_address(exarg_T *,char *,const ReovimExRangeHost *);
extern int32_t reovim_cmd_default_range(exarg_T *,const ReovimExRangeHost *);
extern void reovim_cmd_all_range(exarg_T *,const ReovimExRangeHost *);
extern void reovim_cmd_set_count(exarg_T *,int32_t,bool,const ReovimExRangeHost *);
extern void reovim_cmd_shift_args(exarg_T *,const ReovimExRangeHost *);
extern int reovim_cmd_parse_count(exarg_T *,const char **,bool,const ReovimExRangeHost *);
extern void reovim_cmd_correct_range(exarg_T *);
extern char *reovim_cmd_invalid_range(exarg_T *,const ReovimExRangeHost *);
extern const char *reovim_cmd_addr_error(int,const ReovimExRangeHost *);
