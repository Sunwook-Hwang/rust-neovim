#pragma once
#include "nvim/reovim_autocmd_execution_defs.h"
#include "nvim/reovim_autocmd_dispatch_defs.h"
#include "nvim/reovim_allocation_defs.h"
#include "nvim/getchar_defs.h"
#include "nvim/eval/userfunc.h"
#include "nvim/ex_docmd.h"
extern const ReovimAutocmdEngineHost reovim_autocmd_engine_host;
bool reovim_autocmd_engine(event_T,char *,char *,bool,int,buf_T *,exarg_T *,Object *,const ReovimAutocmdEngineHost *);
