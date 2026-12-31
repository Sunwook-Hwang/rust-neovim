#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimProviderHost {
 const ReovimEvaluatorHost *evaluator;
 const void *user;
 void *scope;
 const sctx_T *script;
 const garray_T *stack;
 char *const *filename,*const *pattern;
 const bool *full;
 const int *buffer;
 int *nesting;
 bool (*deferred_safe)(void);
 const int *load_plugins;
 void (*diagnostic)(int,const char *,const char *);
} ReovimProviderHost;
extern const ReovimProviderHost reovim_provider_host;
extern bool reovim_provider_has(const ReovimProviderHost *host, const char *feat, bool throw_if_fast);
extern typval_T reovim_provider_call(const ReovimProviderHost *host, char *provider, char *method, list_T *arguments, bool discard);
extern void reovim_provider_eval(const ReovimProviderHost *host, char *name, typval_T *argvars, typval_T *rettv);

extern void reovim_f_py3eval(const ReovimProviderHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_perleval(const ReovimProviderHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_rubyeval(const ReovimProviderHost *host, typval_T *argvars, typval_T *rettv);
