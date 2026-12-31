#pragma once
#include "nvim/reovim_autocmd_context_defs.h"
#include "nvim/os/time_defs.h"
typedef struct {

} ReovimAutocmdTriggerHost;
extern const ReovimAutocmdTriggerHost reovim_autocmd_trigger_host;
void reovim_autocmd_resume(void **,const ReovimAutocmdTriggerHost *);
void reovim_autocmd_suspend_resume(bool,const ReovimAutocmdTriggerHost *);
void reovim_autocmd_ui(uint64_t,bool,const ReovimAutocmdTriggerHost *);
void reovim_autocmd_focus(bool,const ReovimAutocmdTriggerHost *);
bool reovim_autocmd_filetype(buf_T *,bool,const ReovimAutocmdTriggerHost *);
