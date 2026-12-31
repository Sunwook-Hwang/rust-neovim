#pragma once
#include "nvim/reovim_evaluator_defs.h"
#ifndef REOVIM_FWD_CODEC_HOSTS
#define REOVIM_FWD_CODEC_HOSTS
typedef struct ReovimShaHost ReovimShaHost;
extern const ReovimShaHost reovim_sha_host;
#endif
typedef struct ReovimTextBuiltinHost {
 const ReovimEvaluatorHost *evaluator;
} ReovimTextBuiltinHost;
extern const ReovimTextBuiltinHost reovim_text_builtin_host;
extern void reovim_f_setfperm(const ReovimTextBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_sha256(const ReovimTextBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_shellescape(const ReovimTextBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_keytrans(const ReovimTextBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_gettext(const ReovimTextBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_interrupt(const ReovimTextBuiltinHost *,typval_T *argvars, typval_T *rettv);
