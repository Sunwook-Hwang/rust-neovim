#pragma once
#include "nvim/reovim_highlight_group_boundary_defs.h"
#include "nvim/decoration.h"
#ifndef REOVIM_FWD_DECORATION_HOST
#define REOVIM_FWD_DECORATION_HOST
typedef struct ReovimDecorationHost ReovimDecorationHost;
extern const ReovimDecorationHost reovim_decoration_host;
#endif
#include "nvim/reovim_allocation_defs.h"
typedef struct ReovimDecorationLifecycleHost {
 const ReovimAllocationHost *allocation;
 const ReovimDecorationHost *decoration;
 DecorState *state;
 const ReovimHighlightGroupBoundaryHost *groups;
 bool (*any_folding)(win_T *);
} ReovimDecorationLifecycleHost;
extern const ReovimDecorationLifecycleHost reovim_decoration_lifecycle_host;
DecorVirtText *reovim_decor_put_vt(DecorVirtText,DecorVirtText *,const ReovimDecorationLifecycleHost *);
void reovim_decor_redraw_end(DecorState *);
void reovim_decor_state_free(DecorState *,const ReovimDecorationLifecycleHost *);
void reovim_decor_state_invalidate(buf_T *,const ReovimDecorationLifecycleHost *);
bool reovim_decor_virt_pos(const DecorRange *);
VirtTextPos reovim_decor_virt_pos_kind(const DecorRange *);
Object reovim_hl_group_name(int,bool,const ReovimDecorationLifecycleHost *);
bool reovim_win_lines_concealed(win_T *,const ReovimDecorationLifecycleHost *);
