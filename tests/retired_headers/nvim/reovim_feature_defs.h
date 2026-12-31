#pragma once
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/reovim_provider_defs.h"
typedef struct ReovimFeatureHost {
 const ReovimEvaluatorHost *evaluator;
 const ReovimProviderHost *provider;
 const char *const *names;
 size_t count;
 bool unix;
 const int *starting;
 const bool *stdin_tty,*stdout_tty;
 win_T *const *window;
 int shell_error;
 int *wsl_cache;
} ReovimFeatureHost;
extern const ReovimFeatureHost reovim_feature_host;
extern void reovim_f_has(const ReovimFeatureHost *,typval_T *,typval_T *);
extern bool reovim_has_wsl(const ReovimFeatureHost *);
