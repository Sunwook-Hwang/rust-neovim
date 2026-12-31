#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimSystemHost {
 const ReovimEvaluatorHost *evaluator;
 void *(*find_buffer)(int);
 linenr_T (*lines)(void *);
 char *(*line)(void *,linenr_T);
 void (*missing_buffer)(varnumber_T);
 char **(*shell_argv)(const char *,const char *);
 void (*free_argv)(char **);
 bool (*executable)(const char *,char **,bool);
 void (*diagnostic)(int,const char *);
 const int *profiling;
 int profile_yes;
 const OptInt *verbose;
 char *(*describe)(char **);
 void (*verbose_message)(const char *);
 void (*profile_enter)(proftime_T *),(*profile_exit)(proftime_T *);
 int (*execute)(char **,const char *,size_t,char **,size_t *);
 void (*shell_error)(varnumber_T);
 bool crnl;
 void (*reader_free)(CallbackReader *);
 void *channels;size_t channel_type,channel_process;int process_type;bool (*process_stopped)(void *);
} ReovimSystemHost;
extern const ReovimSystemHost reovim_system_host;
extern char *reovim_system_save_string(const ReovimSystemHost *host, typval_T *tv, ptrdiff_t *const len, bool endnl, bool crlf);
extern char **reovim_system_argv(const ReovimSystemHost *host, typval_T *cmd_tv, const char **cmd, bool *executable);
extern void reovim_system_output(const ReovimSystemHost *host, typval_T *argvars, typval_T *rettv, bool retlist);
extern void reovim_f_system(const ReovimSystemHost *host, typval_T *argvars, typval_T *rettv);
extern void reovim_f_systemlist(const ReovimSystemHost *host, typval_T *argvars, typval_T *rettv);

extern bool reovim_system_job_callbacks(const ReovimSystemHost *,dict_T *,CallbackReader *,CallbackReader *,Callback *);

extern Channel *reovim_system_find_job(const ReovimSystemHost *,uint64_t,bool);
