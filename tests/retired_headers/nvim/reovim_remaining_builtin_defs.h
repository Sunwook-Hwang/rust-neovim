#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimUserFunctionHost ReovimUserFunctionHost;
extern const ReovimUserFunctionHost reovim_user_function_host;
#include "nvim/eval/funcs.h"
#include "nvim/tag.h"
typedef struct ReovimRemainingBuiltinHost {
 const ReovimEvaluatorHost *evaluator;
 const ReovimUserFunctionHost *user;
 const EvalFuncDef *definitions;
 int *name_index;char *io;size_t path_capacity;int menu_all;
 int *emsg_off;const int64_t *verbose;const int *wild_ignore_case;
 char **completeslash;char *empty_option;
 const size_t *expand_fields;const int *expand_constants;
 int user_command;unsigned int nospace;
} ReovimRemainingBuiltinHost;

typedef struct ReovimSearchFlagHost {const ReovimValueHost *values;int *wrapscan;int masks[8];} ReovimSearchFlagHost;
