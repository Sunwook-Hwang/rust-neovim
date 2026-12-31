#pragma once
#include "nvim/reovim_command_execution_defs.h"
#include "nvim/reovim_ex_cleanup_defs.h"
typedef struct {
 const ReovimCommandExecutionHost *execution;
 const ReovimExCleanupHost *cleanup;
 LineGetter source_getter,loop_getter;
 int *recursive;
 bool *interrupted,*did_endif;
 int *redraw_disabled,*no_wait;
 bool *need_wait,*did_any;
 const int *debug_tick,*debug_level;
 char **repeat,**last,**new_last;
 int (*func_level)(void *);
 char *(*func_name)(void *);
 int32_t *(*func_breakpoint)(void *);
 int *(*func_tick)(void *);
 char *(*source_name)(void);
 int32_t *(*source_line)(void);
 int (*func_abort)(void *);
 int (*func_ended)(void *);
 void (*func_end)(void *);
 void (*func_start)(void *);
 void (*script_end)(void);
 void (*script_start)(void);
 int32_t (*find_breakpoint)(bool,char *,int32_t);
 void (*breakpoint)(char *,int32_t);
 bool (*has_ui)(void);
 void (*block_append)(size_t,const char *);
 void (*block_leave)(void);
 void (*message_start)(void);
 void (*breakcheck)(void);
 void (*debug)(const char *);
 void (*wait_return)(int);
} ReovimCommandlineHost;
extern const ReovimCommandlineHost reovim_commandline_host;
extern int reovim_do_cmdline(char *,LineGetter,void *,int,const ReovimCommandlineHost *);
