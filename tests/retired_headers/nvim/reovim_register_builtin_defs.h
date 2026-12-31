#pragma once
#include "nvim/normal_defs.h"
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/reovim_text_defs.h"
typedef struct ReovimRegisterBuiltinHost {
 const ReovimEvaluatorHost *evaluator;
 const ReovimTextHost *text;
 int vim_register,flags[2],motions[4];
 const int *executing,*recording,*recorded;
} ReovimRegisterBuiltinHost;
extern const ReovimRegisterBuiltinHost reovim_register_builtin_host;
extern int reovim_getreg_get_regname(const ReovimRegisterBuiltinHost *,typval_T *argvars);
extern void reovim_f_getreg(const ReovimRegisterBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_getregtype(const ReovimRegisterBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern int reovim_get_yank_type(const ReovimRegisterBuiltinHost *,char **const pp, MotionType *const yank_type, int *const block_len);
extern void reovim_f_getreginfo(const ReovimRegisterBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_return_register(const ReovimRegisterBuiltinHost *,int regname, typval_T *rettv);
extern void reovim_f_reg_executing(const ReovimRegisterBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_reg_recording(const ReovimRegisterBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_reg_recorded(const ReovimRegisterBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_setreg(const ReovimRegisterBuiltinHost *,typval_T *argvars, typval_T *rettv);
