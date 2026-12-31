#pragma once
#include "nvim/reovim_autocmd_engine_defs.h"
#include "nvim/reovim_autocmd_commands_defs.h"
#include "nvim/grid_defs.h"
#include "nvim/eval/vars.h"
#include "nvim/eval.h"
typedef kvec_t(aucmdwin_T) ReovimAutocmdWindows;
// Address token since Phase 6N: the Rust ContextHost is a `u8`.
typedef unsigned char ReovimAutocmdContextHost;
extern const ReovimAutocmdContextHost reovim_autocmd_context_host;
bool reovim_autocmd_is_window(win_T *win,const ReovimAutocmdContextHost *);
void reovim_autocmd_prepare(aco_save_T *aco, buf_T *buf,const ReovimAutocmdContextHost *);
void reovim_autocmd_restore(aco_save_T *aco,const ReovimAutocmdContextHost *);
void reovim_autocmd_all_buffers(exarg_T *eap,const ReovimAutocmdContextHost *);
void reovim_autocmd_defer(event_T event, char *fname, char *fname_io, int group, buf_T *buf, exarg_T *eap,
                 Object *data,const ReovimAutocmdContextHost *);
void reovim_autocmd_deferred(void **argv,const ReovimAutocmdContextHost *);
