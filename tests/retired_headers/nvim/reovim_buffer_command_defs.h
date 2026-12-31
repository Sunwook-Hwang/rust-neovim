#pragma once
#include "nvim/reovim_ex_navigation_defs.h"
#include "nvim/reovim_ex_setting_defs.h"
#include "nvim/reovim_ex_service_defs.h"
#include "nvim/eval/typval_defs.h"
#include "nvim/autocmd_defs.h"
typedef struct {
 const ReovimExRangeHost *range;
 const ReovimExNavigationHost *navigation;
 const ReovimExSettingHost *settings;
 const ReovimExServiceHost *services;
 const size_t *offsets;
 const int *ids;
 const int *autowrite,*autowrite_all,*write,*confirm,*modifier_flags;
 int *modifier_tab;
 bool *exiting;
 const int *get_busy;
 int *message_row;
 const int *command_row;
 int *message_col;
 bool *message_out;
 const bool *message_any;
 int *no_wait;
 bool *list_busy;
 const bool *interrupted;
 int *overwrite;
 win_T *const *previous_window;
 int *no_check,*emsg_off;
 void (*set_ref)(bufref_T *,buf_T *);
 bool (*valid_ref)(bufref_T *);
 bool (*changed)(buf_T *);
 bool (*dontwrite)(const buf_T *);
 bool (*hide)(const buf_T *);
 int (*write_buffer)(buf_T *,char *,char *,int32_t,int32_t,exarg_T *,bool,bool,bool,bool);
 int (*check_overwrite)(exarg_T *,buf_T *,char *,char *,bool);
 void (*no_write)(void);
 buf_T *(*find_buffer)(int);
 char *(*special_name)(buf_T *);
 void (*mark)(void);
 bool (*editing_argument)(win_T *);
 void (*argument_file)(exarg_T *,int);
 void (*quickfix_first)(exarg_T *);
 void (*quickfix_next)(exarg_T *);
 void (*argument_list)(char *);
 void (*all)(exarg_T *);
 void (*rewind)(exarg_T *);
 int (*timestamp)(buf_T *);
 int (*timestamps)(int);
 bool (*swap_command)(char *,int32_t);
 void (*variable_string)(VimVarIndex,const char *,ptrdiff_t);
 int (*full_name)(const char *,char *,size_t,bool);
} ReovimBufferCommandHost;
extern const ReovimBufferCommandHost reovim_buffer_command_host;
extern int reovim_cmd_autowrite(buf_T *,bool,const ReovimBufferCommandHost *);
extern void reovim_cmd_autowrite_all(const ReovimBufferCommandHost *);
extern bool reovim_cmd_check_changed(buf_T *,int,const ReovimBufferCommandHost *);
extern void reovim_cmd_dialog_changed(buf_T *,bool,const ReovimBufferCommandHost *);
extern bool reovim_cmd_close_terminal(buf_T *,const ReovimBufferCommandHost *);
extern bool reovim_cmd_can_abandon(buf_T *,bool,const ReovimBufferCommandHost *);
extern void reovim_cmd_add_buffer_number(int *,int *,int);
extern bool reovim_cmd_changed_any(bool,bool,const ReovimBufferCommandHost *);
extern int reovim_cmd_check_filename(const ReovimBufferCommandHost *);
extern int reovim_cmd_write_all(buf_T *,bool,const ReovimBufferCommandHost *);
extern void reovim_ex_listdo(exarg_T *,const ReovimBufferCommandHost *);
extern void reovim_ex_compiler(exarg_T *,const ReovimBufferCommandHost *);
extern void reovim_ex_checktime(exarg_T *,const ReovimBufferCommandHost *);
extern void reovim_ex_drop(exarg_T *,const ReovimBufferCommandHost *);
extern void reovim_script_host_execute(const char *,exarg_T *,const ReovimBufferCommandHost *);
extern void reovim_script_host_file(const char *,exarg_T *,const ReovimBufferCommandHost *);
extern void reovim_script_host_range(const char *,exarg_T *,const ReovimBufferCommandHost *);
