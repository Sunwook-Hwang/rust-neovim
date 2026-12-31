#pragma once
#include "nvim/reovim_input_register_defs.h"
#ifndef REOVIM_FWD_MEMLINE_HOST
#define REOVIM_FWD_MEMLINE_HOST
typedef struct ReovimMemlineHost ReovimMemlineHost;
extern const ReovimMemlineHost reovim_memline_host;
#endif
#include "nvim/reovim_text_defs.h"
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/normal_defs.h"
typedef unsigned char ReovimRegisterControllerHost;  // address token (batch 24 z1)
extern const ReovimRegisterControllerHost reovim_register_controller_host;
void reovim_format_reg_type(MotionType,colnr_T,char *,size_t);
void reovim_op_yank_reg(oparg_T *,bool,yankreg_T *,bool,const ReovimRegisterControllerHost *);
void reovim_do_autocmd_textyankpost(oparg_T *,yankreg_T *,const ReovimRegisterControllerHost *);
void reovim_ex_display(exarg_T *,const ReovimRegisterControllerHost *);
