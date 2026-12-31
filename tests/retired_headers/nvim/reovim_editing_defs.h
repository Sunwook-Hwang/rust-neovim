#pragma once
#include "nvim/reovim_normal_command_defs.h"
#include "nvim/reovim_ex_display_defs.h"
typedef struct {
 const ReovimNormalCommandHost *normal;
 const ReovimExDisplayHost *display;
 const size_t *offsets;
 const int *ids;
 bool *exmode,*pressed_return,*no_reprint;
 int *message_row,*command_row,*lines_left;
 char *(*ex_getter)(int,void *,int,bool);
 void (*mode_changed)(void);
 int64_t (*tick)(const buf_T *);
 void (*flush_scroll)(void);
 void (*print)(int32_t,bool,bool);
 void (*clear_message)(void);
 const char *(*error_text)(int);
 int (*write)(exarg_T *);
 bool (*close_tab)(win_T *,int,tabpage_T *,bool);
 bool (*autocmd_window)(win_T *);
 bool (*can_set_buffer)(int);
 char *(*find_option)(void);
 char *(*find_path)(char *,size_t,int,int,char *,char **,char **);
 void (*cleanup_search)(void *);
 const int *global_busy;
 bool (*message)(const char *,int);
 bool *pending_exmode,*readonly;
 bool (*cmdline_ui)(void);
 void (*leave_cmdline)(void);
 void (*stuff)(const char *);
 void (*enter_normal)(bool,bool);
 int (*edit_buffer)(int,char *,char *,exarg_T *,int32_t,int,win_T *);
 bool (*text_or_buffer_locked)(void);
 void (*enter_cleanup)(cleanup_T *);
 void (*leave_cleanup)(cleanup_T *);
 void (*check_argument)(win_T *);
 tabpage_T *(*new_tab)(int,char *,bool,win_T **);
 int (*split)(int,int);
 void (*scrollbind)(bool);

} ReovimEditingHost;
extern const ReovimEditingHost reovim_editing_host;
extern void reovim_ex_exit(exarg_T *,const ReovimEditingHost *);
extern void reovim_ex_quit(exarg_T *,const ReovimEditingHost *);
extern void reovim_ex_quitall(exarg_T *,const ReovimEditingHost *);
extern void reovim_ex_window_close(int,win_T *,tabpage_T *,const ReovimEditingHost *);
extern void reovim_do_exmode(const ReovimEditingHost *);
extern void reovim_ex_find(exarg_T *,const ReovimEditingHost *);
extern void reovim_ex_preview_edit(exarg_T *,const ReovimEditingHost *);
extern void reovim_do_exedit(exarg_T *,win_T *,const ReovimEditingHost *);
extern void reovim_ex_splitview(exarg_T *,const ReovimEditingHost *);
