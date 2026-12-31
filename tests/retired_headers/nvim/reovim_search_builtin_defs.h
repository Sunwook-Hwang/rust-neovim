#pragma once
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/reovim_remaining_builtin_defs.h"
#include "nvim/search.h"
typedef struct ReovimSearchBuiltinHost {
 const ReovimEvaluatorHost *evaluator;const ReovimSearchFlagHost *flags;
 int *wrapscan;char **cpoptions;char *empty_option;
 win_T *const *window;buf_T *const *buffer;size_t cursor,wanted;
} ReovimSearchBuiltinHost;
