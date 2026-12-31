#pragma once
#include "nvim/reovim_autocmd_registry_defs.h"
#include "nvim/reovim_autocmd_metadata_defs.h"
typedef struct {

} ReovimAutocmdGroupHost;
extern const ReovimAutocmdGroupHost reovim_autocmd_group_host;
void reovim_autocmd_group_map_delete(int id, const char *name,const ReovimAutocmdGroupHost *);
const char *reovim_autocmd_deleted_group(const ReovimAutocmdGroupHost *);
int reovim_autocmd_group_add(const char *name,const ReovimAutocmdGroupHost *);
int reovim_autocmd_group_find(const char *name,const ReovimAutocmdGroupHost *);
char *reovim_autocmd_group_name(int group,const ReovimAutocmdGroupHost *);
bool reovim_autocmd_group_exists(const char *name,const ReovimAutocmdGroupHost *);
void reovim_autocmd_group_delete(char *name, bool stupid_legacy_mode,const ReovimAutocmdGroupHost *);
int reovim_autocmd_argument_group(char **argp,const ReovimAutocmdGroupHost *);
char *reovim_autocmd_event_skip(char *arg, bool have_group,const ReovimAutocmdGroupHost *);
bool reovim_autocmd_exists(const char *const arg,const ReovimAutocmdGroupHost *);
char *reovim_autocmd_expand_group(expand_T *xp, int idx,const ReovimAutocmdGroupHost *);
char *reovim_autocmd_expand_event(expand_T *xp, int idx,const ReovimAutocmdGroupHost *);
char *reovim_autocmd_event_no_group(expand_T *xp, int idx, bool win,const ReovimAutocmdGroupHost *);
