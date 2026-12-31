#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimSyntaxBuiltinHost {
 const ReovimEvaluatorHost *evaluator;
 win_T *const *window;
 buf_T *const *buffer;
 size_t offsets[3];
 int attributes[15],conceal;
} ReovimSyntaxBuiltinHost;
extern const ReovimSyntaxBuiltinHost reovim_syntax_builtin_host;
extern void reovim_f_synID(const ReovimSyntaxBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_synIDattr(const ReovimSyntaxBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_synIDtrans(const ReovimSyntaxBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_synconcealed(const ReovimSyntaxBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_synstack(const ReovimSyntaxBuiltinHost *,typval_T *,typval_T *);
