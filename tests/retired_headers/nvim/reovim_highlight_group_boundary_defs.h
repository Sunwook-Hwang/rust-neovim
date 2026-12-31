#pragma once
#include "nvim/reovim_highlight_group_defs.h"
#include "nvim/reovim_allocation_defs.h"
typedef struct ReovimHighlightGroupBoundaryHost {
 const ReovimHighlightGroupHost *groups;const ReovimAllocationHost *allocation;
 Map(cstr_t,int) *names;Arena *arena;const char *const *initial_commandline;void (*delay)(uint64_t,bool);
} ReovimHighlightGroupBoundaryHost;
extern const ReovimHighlightGroupBoundaryHost reovim_highlight_group_boundary_host;
char * reovim_group_get_highlight_name(expand_T *const xp,int idx,const ReovimHighlightGroupBoundaryHost *host);
void reovim_group_highlight_list_two(int cnt,int id,const ReovimHighlightGroupBoundaryHost *host);
int reovim_group_syn_get_final_id(int hl_id,const ReovimHighlightGroupBoundaryHost *host);
int reovim_group_syn_id2attr(int hl_id,const ReovimHighlightGroupBoundaryHost *host);
char * reovim_group_syn_id2name(int id,const ReovimHighlightGroupBoundaryHost *host);
int reovim_group_highlight_exists(const char *name,const ReovimHighlightGroupBoundaryHost *host);
int reovim_group_syn_name2attr(const char *name,const ReovimHighlightGroupBoundaryHost *host);
int reovim_group_syn_name2id(const char *name,const ReovimHighlightGroupBoundaryHost *host);
void reovim_group_free_highlight(const ReovimHighlightGroupBoundaryHost *host);
void reovim_group_syn_init_cmdline_highlight(bool reset,bool init,const ReovimHighlightGroupBoundaryHost *host);
int reovim_group_highlight_link_id(int id,const ReovimHighlightGroupBoundaryHost *host);
char * reovim_group_highlight_group_name(int id,const ReovimHighlightGroupBoundaryHost *host);
int reovim_group_highlight_num_groups(const ReovimHighlightGroupBoundaryHost *host);
