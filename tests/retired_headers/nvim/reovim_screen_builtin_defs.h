#pragma once
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/grid_defs.h"
typedef struct ReovimScreenBuiltinHost {
 const ReovimEvaluatorHost *evaluator;
} ReovimScreenBuiltinHost;
extern const ReovimScreenBuiltinHost reovim_screen_builtin_host;
extern void reovim_screenchar_adjust(const ReovimScreenBuiltinHost *,ScreenGrid **grid, int *row, int *col);
extern void reovim_f_screenattr(const ReovimScreenBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_screenchar(const ReovimScreenBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_screenchars(const ReovimScreenBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_screenstring(const ReovimScreenBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_screencol(const ReovimScreenBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_screenrow(const ReovimScreenBuiltinHost *,typval_T *argvars, typval_T *rettv);
