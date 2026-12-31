#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimBufferBuiltinHost {
 const ReovimEvaluatorHost *evaluator;
 buf_T *const *current,*const *last;
 int *magic;
 char **compatibility,*empty;
 int *emsg_off;
} ReovimBufferBuiltinHost;
extern const ReovimBufferBuiltinHost reovim_buffer_builtin_host;
extern buf_T *reovim_tv_get_buf(const ReovimBufferBuiltinHost *,typval_T *tv, int curtab_only);
extern buf_T *reovim_tv_get_buf_from_arg(const ReovimBufferBuiltinHost *,typval_T *const tv);
extern buf_T *reovim_get_buf_arg(const ReovimBufferBuiltinHost *,typval_T *arg);
