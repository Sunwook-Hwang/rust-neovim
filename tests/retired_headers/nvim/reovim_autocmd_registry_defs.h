#pragma once
#include "nvim/autocmd.h"
#include "nvim/map_defs.h"
#include "nvim/reovim_garray_defs.h"
#include "nvim/reovim_expression_defs.h"
typedef struct {

} ReovimAutocmdRegistryHost;
extern const ReovimAutocmdRegistryHost reovim_autocmd_registry_host;
void reovim_autocmd_release(AutoCmd *ac,const ReovimAutocmdRegistryHost *);
void reovim_autocmd_cleanup(const ReovimAutocmdRegistryHost *);
void reovim_autocmd_delete_group_event(event_T event, int group,const ReovimAutocmdRegistryHost *);
AutoCmdVec *reovim_autocmd_commands(event_T event,const ReovimAutocmdRegistryHost *);
bool reovim_autocmd_delete_id(int64_t id,const ReovimAutocmdRegistryHost *);
void reovim_autocmd_free_all(const ReovimAutocmdRegistryHost *);
char *reovim_autocmd_handler_string(AutoCmd *ac,const ReovimAutocmdRegistryHost *);
