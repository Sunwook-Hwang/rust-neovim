#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct {
 const ReovimEvaluatorHost *evaluator;
 const void *user;
 int argv_index;
 const garray_T *stack;
} ReovimLifecycleHost;
extern const ReovimLifecycleHost reovim_lifecycle_host;
extern void reovim_lifecycle_init(const ReovimLifecycleHost *host);
extern void reovim_lifecycle_clear(const ReovimLifecycleHost *host);
extern char *reovim_lifecycle_string(const ReovimLifecycleHost *host, char *arg, const bool join_list, const bool use_simple_function);
extern typval_T *reovim_lifecycle_expression(const ReovimLifecycleHost *host, char *arg, exarg_T *eap);
extern void reovim_lifecycle_argv(const ReovimLifecycleHost *host, char **argv, int argc);
extern int reovim_lifecycle_callback_depth(const ReovimLifecycleHost *host);
extern bool reovim_lifecycle_luafunc(const ReovimLifecycleHost *host, partial_T *partial);
extern bool reovim_lifecycle_lua_value(const ReovimLifecycleHost *host, typval_T *tv);

extern void reovim_lifecycle_source_name(const ReovimLifecycleHost *,char *,size_t);
