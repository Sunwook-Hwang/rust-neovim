#pragma once
#include "nvim/reovim_ex_exception_defs.h"
typedef struct {
 const ReovimExExceptionHost *primitive;
 except_T **caught;
 const int64_t *verbose;
 const int *debug;
 int *silent,*no_wait,*scroll,*command_row;
 const int *message_row;
 char **verbose_file;
 char *io;
 size_t io_size;
 bool *suppress;
 char *(*source_name)(void);
 linenr_T (*source_line)(void);
 list_T *(*stacktrace)(void);
 void (*list_ref)(list_T *),(*list_unref)(list_T *);
 void (*set_string)(int,const char *,ptrdiff_t);
 void (*set_list)(list_T *);
 size_t (*format_point)(char *,size_t,const char *,const char *,int64_t);
 const char *(*text)(int);
 void (*emit)(const char *,const char *),(*puts)(const char *);
 void (*verbose_enter)(void),(*verbose_leave)(void);
 void (*internal_error)(const char *),(*error)(const char *);
 void (*do_throw)(cstack_T *);
 bool (*interrupt_throws)(void);
} ReovimExLifecycleHost;
extern const ReovimExLifecycleHost reovim_ex_lifecycle_host;
extern char *reovim_get_exception_string(void *,except_type_T,const char *,bool *,const ReovimExLifecycleHost *);
extern int reovim_throw_exception(void *,except_type_T,const char *,const ReovimExLifecycleHost *);
extern void reovim_discard_exception(except_T *,bool,const ReovimExLifecycleHost *);
extern void reovim_discard_current_exception(const ReovimExLifecycleHost *);
extern void reovim_catch_exception(except_T *,const ReovimExLifecycleHost *);
extern void reovim_finish_exception(except_T *,const ReovimExLifecycleHost *);
extern void reovim_do_errthrow(cstack_T *,const char *,const ReovimExLifecycleHost *);
extern bool reovim_do_intthrow(cstack_T *,const ReovimExLifecycleHost *);
