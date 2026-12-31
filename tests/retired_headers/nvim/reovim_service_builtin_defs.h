#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimServiceBuiltinHost {
 const ReovimEvaluatorHost *evaluator;
 int dialog_types[5];
} ReovimServiceBuiltinHost;
extern const ReovimServiceBuiltinHost reovim_service_builtin_host;
extern void reovim_f_confirm(const ReovimServiceBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_libcall_common(const ReovimServiceBuiltinHost *,typval_T *argvars, typval_T *rettv, int out_type);
extern void reovim_f_libcall(const ReovimServiceBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_libcallnr(const ReovimServiceBuiltinHost *,typval_T *argvars, typval_T *rettv);
