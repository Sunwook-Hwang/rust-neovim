#pragma once
#include "nvim/reovim_filename_defs.h"
#include "nvim/reovim_ex_operation_defs.h"
#include "nvim/reovim_quit_defs.h"
#include "nvim/reovim_ex_lifecycle_defs.h"
#include "nvim/reovim_ex_service_defs.h"
#include "nvim/reovim_ex_line_defs.h"
#include "nvim/getchar_defs.h"
#include "nvim/ex_docmd.h"
#include "nvim/runtime_defs.h"
struct dbg_stuff;
typedef struct {
 const ReovimExRangeHost *range;
 const ReovimExOperationHost *operations;
 const ReovimQuitHost *lifecycle;
 const ReovimExLifecycleHost *exceptions;
 const ReovimFilenameHost *filename;
 const ReovimExServiceHost *services;
 const ReovimExLineHost *lines;
 const size_t *offsets;
 const int *ids;
 int *scroll,*restart;
 bool *did_out;
 int *state;
 bool *finish;
 int *count,*register_number;
 bool *pending_register,*force_restart;
 const typebuf_T *type_buffer;
 bool *from_register;
 int *normal_busy;
 const int64_t *maximum_depth;
 int *postponed_flags,*postponed_tab;
 const int *modifier_split,*modifier_tab;
 bool *synced,*check_stack;
 const int *profiling;
 void (*save_typeahead)(tasave_T *);
 void (*restore_typeahead)(tasave_T *);
 void (*shape)(void);
 int (*execute_register)(int,int,int,int);
 void (*beep)(void);
 bool (*stuff_empty)(void);
 LineGetter ex_getter;
 int (*typed)(void);
 int (*peek)(void);
 void (*update_cursor)(void);
 void (*normal)(oparg_T *,bool);
 int (*insert)(char *,int,int,bool,bool);
 void (*cursor_moved)(win_T *);
 void (*mouse)(void);
 void (*window_command)(int,int,int);
 int32_t (*virtual_topline)(win_T *);
 int (*filled_lines)(win_T *,int32_t,int32_t);
 int64_t (*scrolloff)(win_T *);
 bool (*scroll_up)(win_T *,int32_t,bool);
 bool (*scroll_down)(win_T *,int32_t,int);
 void (*correct_cursor)(win_T *);
 void (*check_mark)(void);
 void (*verbose_enter)(void);
 void (*verbose_leave)(void);
 void (*puts)(const char *);
 char *(*exception_variable)(char *);
 char *(*throwpoint_variable)(char *);
 const void *function_getter,*source_getter;
 void (*function_line)(void *);
 void (*script_line)(void);
 void (*estack_check)(int);
 void (*multiline_error)(const char *,bool);
} ReovimNormalCommandHost;
extern const ReovimNormalCommandHost reovim_normal_command_host;
extern bool reovim_save_current_state(save_state_T *,const ReovimNormalCommandHost *);
extern void reovim_restore_current_state(save_state_T *,const ReovimNormalCommandHost *);
extern void reovim_save_debug(struct dbg_stuff *,const ReovimNormalCommandHost *);
extern void reovim_restore_debug(struct dbg_stuff *,const ReovimNormalCommandHost *);
extern void reovim_ex_at(exarg_T *,const ReovimNormalCommandHost *);
extern void reovim_execute_normal(bool,bool,const ReovimNormalCommandHost *);
extern void reovim_execute_normal_command(char *,int,bool,const ReovimNormalCommandHost *);
extern void reovim_ex_normal(exarg_T *,const ReovimNormalCommandHost *);
extern void reovim_ex_wincmd(exarg_T *,const ReovimNormalCommandHost *);
extern void reovim_ex_syncbind(const ReovimNormalCommandHost *);
extern void reovim_verbose_command(int32_t,char *,const ReovimNormalCommandHost *);
extern void reovim_ex_profile_command(const exarg_T *,cstack_T *,LineGetter,void *,const ReovimNormalCommandHost *);
extern void reovim_handle_did_throw(const ReovimNormalCommandHost *);
