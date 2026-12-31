#pragma once
#include "nvim/reovim_autocmd_registration_defs.h"
#include "nvim/api/private/defs.h"
#include "nvim/lua/executor.h"
typedef struct {

} ReovimAutocmdExecutionHost;
extern const ReovimAutocmdExecutionHost reovim_autocmd_execution_host;
void reovim_autocmd_next(AutoPatCmd *apc,const ReovimAutocmdExecutionHost *);
bool reovim_autocmd_callback(const AutoCmd *ac, const AutoPatCmd *apc,const ReovimAutocmdExecutionHost *);
char *reovim_autocmd_getnext(int c, void *cookie, int indent, bool do_concat,const ReovimAutocmdExecutionHost *);
bool reovim_autocmd_has_match(event_T event, char *sfname, buf_T *buf,const ReovimAutocmdExecutionHost *);
void reovim_autocmd_termresponse(const String sequence,const ReovimAutocmdExecutionHost *);
