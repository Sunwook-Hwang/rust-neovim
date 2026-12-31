#pragma once
#include "nvim/reovim_ex_range_defs.h"
#include "nvim/reovim_options_defs.h"
typedef struct {
 const ReovimExRangeHost *range;
 const ReovimOptionHost *options;
 size_t did_filetype_offset;
 TriState *detect,*plugin,*indent;
 char *const *files;
 int runtime_flags;
 int (*source)(char *,int);
 int (*autocmd)(char *,bool,bool *);
 int *errors_off;
 char *(*evaluate)(char *,bool,bool);
 void (*kind)(const char *);
 bool (*message)(const char *,int);
 int (*load_colors)(char *);
 void (*highlight)(const char *,bool,bool);
 void (*set_filetype)(const char *);
 bool *no_search;
 const int *search_highlight;
 const int *ids;
} ReovimExSettingHost;
extern const ReovimExSettingHost reovim_ex_setting_host;
extern void reovim_ex_filetype(exarg_T *,const ReovimExSettingHost *);
extern void reovim_filetype_maybe_enable(const ReovimExSettingHost *);
extern void reovim_filetype_plugin_enable(const ReovimExSettingHost *);
extern void reovim_ex_colorscheme(exarg_T *,const ReovimExSettingHost *);
extern void reovim_ex_highlight(exarg_T *,const ReovimExSettingHost *);
extern void reovim_ex_setfiletype(exarg_T *,const ReovimExSettingHost *);
extern void reovim_set_no_hlsearch(bool,const ReovimExSettingHost *);
extern void reovim_ex_nohlsearch(exarg_T *,const ReovimExSettingHost *);
extern void reovim_ex_ni(exarg_T *,const ReovimExSettingHost *);
extern void reovim_ex_script_ni(exarg_T *,const ReovimExSettingHost *);
extern void reovim_ex_wrongmodifier(exarg_T *,const ReovimExSettingHost *);
