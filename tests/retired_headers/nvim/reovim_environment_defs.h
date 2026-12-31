#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimEnvironmentHost {
 const ReovimEvaluatorHost *evaluator;
 bool microsoft;
 int xdg_types[7];
 char separator;
} ReovimEnvironmentHost;
extern const ReovimEnvironmentHost reovim_environment_host;
extern void reovim_f_environ(const ReovimEnvironmentHost *host, typval_T *argvars, typval_T *rettv);
extern void reovim_f_getenv(const ReovimEnvironmentHost *host, typval_T *argvars, typval_T *rettv);
extern void reovim_f_setenv(const ReovimEnvironmentHost *host, typval_T *argvars, typval_T *rettv);
extern void reovim_xdg_var_list(const ReovimEnvironmentHost *host, const XDGVarType xdg, typval_T *rettv);
extern void reovim_f_stdpath(const ReovimEnvironmentHost *host, typval_T *argvars, typval_T *rettv);
extern void reovim_f_hostname(const ReovimEnvironmentHost *host, typval_T *argvars, typval_T *rettv);
extern void reovim_f_getpid(const ReovimEnvironmentHost *host, typval_T *argvars, typval_T *rettv);
extern void reovim_f_localtime(const ReovimEnvironmentHost *host, typval_T *argvars, typval_T *rettv);
extern int reovim_list2proftime(const ReovimEnvironmentHost *host, typval_T *arg, proftime_T *tm);
extern void reovim_f_reltime(const ReovimEnvironmentHost *host, typval_T *argvars, typval_T *rettv);
extern void reovim_f_reltimestr(const ReovimEnvironmentHost *host, typval_T *argvars, typval_T *rettv);
extern void reovim_f_reltimefloat(const ReovimEnvironmentHost *host, typval_T *argvars, typval_T *rettv);
