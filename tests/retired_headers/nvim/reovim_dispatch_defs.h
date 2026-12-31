#pragma once
#include "nvim/reovim_filename_defs.h"
#include "nvim/reovim_ex_operation_defs.h"
#include "nvim/reovim_ex_service_defs.h"
typedef struct {
 const ReovimExRangeHost *range;
 const ReovimExOperationHost *operations;
 const ReovimFilenameHost *filename;
 const ReovimExServiceHost *services;
 cmdmod_T *modifiers;
 const int *ids;
 const size_t *offsets;
 int *sandbox;
 int64_t *verbose;
 int *silent,*scroll,*error_silent;
 const int *errors;
 int *message_col;
 char *const *eventignore;
 const bool *exmode;
 char *exmode_plus;
 const int *command_window,*global_busy;
 void (*set_eventignore)(const char *);
 void (*free_regexp)(regprog_T *);
 int (*redirecting)(void);
 bool (*modifiable)(const buf_T *);
 bool (*text_locked)(void);
 const char *(*locked_message)(void);
 bool (*buffer_locked)(void);
 bool (*folding)(win_T *,int32_t,int32_t *,int32_t *);
 int (*buffer_pattern)(const char *,const char *,bool,bool,bool);
 int (*user_command)(exarg_T *,bool);
 int (*preview_namespace)(void);
 handle_T (*preview_buffer)(void);
} ReovimDispatchHost;
extern const ReovimDispatchHost reovim_dispatch_host;
extern void reovim_apply_cmdmod(cmdmod_T *,const ReovimDispatchHost *);
extern void reovim_undo_cmdmod(cmdmod_T *,const ReovimDispatchHost *);
extern char *reovim_range_without_command(exarg_T *,const ReovimDispatchHost *);
extern int reovim_execute_cmd_body(int *,exarg_T *,const char **,bool,const ReovimDispatchHost *);
extern int reovim_execute_cmd(exarg_T *,CmdParseInfo *,bool,const ReovimDispatchHost *);
