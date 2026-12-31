#pragma once
#include <stddef.h>
#include <stdint.h>
#include "nvim/eval/userfunc.h"
#include "nvim/runtime_defs.h"
#include "nvim/reovim_garray_defs.h"
typedef struct {
 uint64_t (*clock)(void);
 const uint64_t *wait;
 linenr_T (*source_line)(void);
 void *(*calloc)(size_t, size_t);
 garray_T *scripts;
 const sctx_T *context;
 const ReovimArrayHost *arrays;
 funccall_T *(*current_call)(void);
} ReovimProfileHost;
extern void reovim_profile_function_init(ufunc_T *, const ReovimProfileHost *);
extern void reovim_profile_function_line_start(void *, const ReovimProfileHost *);
extern void reovim_profile_function_line_exec(void *);
extern void reovim_profile_function_line_end(void *, const ReovimProfileHost *);
extern int reovim_profile_total_compare(const void *, const void *);
extern int reovim_profile_self_compare(const void *, const void *);
extern void reovim_profile_input_start(uint64_t *, uint64_t (*)(void));
extern void reovim_profile_input_end(uint64_t *, uint64_t *, uint64_t (*)(void));
extern void reovim_profile_script_init(scriptitem_T *, const ReovimProfileHost *);
extern void reovim_profile_script_save(uint64_t *, const ReovimProfileHost *);
extern void reovim_profile_script_restore(const uint64_t *, const ReovimProfileHost *);
extern void reovim_profile_script_line_start(const ReovimProfileHost *);
extern void reovim_profile_script_line_exec(const ReovimProfileHost *);
extern void reovim_profile_script_line_end(const ReovimProfileHost *);
extern bool reovim_profile_script_force(const ReovimProfileHost *);
extern void reovim_profile_child_enter(uint64_t *, const ReovimProfileHost *);
extern void reovim_profile_child_exit(uint64_t *, const ReovimProfileHost *);

#include <stdio.h>
typedef struct ReovimStartupHost {
 uint64_t (*clock)(void);
 FILE **file;
 uint64_t *start,*previous;
 char **buffer;
 void *(*allocate)(size_t);
 void (*free)(void *);
 FILE *(*stderr_stream)(void);
 const char *(*translate)(const char *);
 const char *not_open;
 int buffered_mode;
} ReovimStartupHost;
extern void reovim_startup_push(uint64_t *, uint64_t *,const ReovimStartupHost *);
extern void reovim_startup_pop(uint64_t,uint64_t *);
extern void reovim_startup_difference(uint64_t,uint64_t,FILE *);
extern void reovim_startup_start(const char *,const ReovimStartupHost *);
extern void reovim_startup_message(const char *,const uint64_t *,const ReovimStartupHost *);
extern void reovim_startup_init(const char *,const char *,const ReovimStartupHost *);
extern void reovim_startup_finish(const ReovimStartupHost *);

typedef struct {
 const ReovimProfileHost *profile;
 hashtab_T *(*table)(void);
 const char *removed;
 char **filename;
 void (*free)(void *);
} ReovimProfileResetHost;
extern void reovim_profile_reset(const ReovimProfileResetHost *);
extern char *reovim_profile_completion_name(int,int,char *const *);
extern void reovim_profile_completion_context(expand_T *,const char *,int *,const size_t *,const int *);

typedef struct {
 const ReovimProfileHost *profile;
 const ReovimProfileResetHost *reset;
 hashtab_T *(*table)(void);
 const char *removed;
 char **filename;
 void *(*allocate)(size_t);
 void (*free)(void *);
 char *message_buffer;
 char *(*script_name)(sctx_T,bool *);
 FILE *(*open)(const char *,const char *);
 bool (*read)(char *,int,FILE *);
 char *io;
 int io_size;
 void (*not_open)(const char *);
 int *state;
 char *(*expand)(char *,bool);
 void (*set_profiling)(int64_t);
 void (*error)(const char *);
 void (*break_add)(exarg_T *);
} ReovimProfileReportHost;
extern void reovim_profile_report_line(FILE *,int,const uint64_t *,const uint64_t *,bool,const ReovimProfileReportHost *);
extern void reovim_profile_report_sorted(FILE *,ufunc_T **,int,const char *,bool,const ReovimProfileReportHost *);
extern void reovim_profile_report_functions(FILE *,const ReovimProfileReportHost *);
extern void reovim_profile_report_scripts(FILE *,const ReovimProfileReportHost *);
extern void reovim_profile_dump(const ReovimProfileReportHost *);
extern void reovim_profile_command(exarg_T *,uint64_t *,const ReovimProfileReportHost *);
