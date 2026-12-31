#pragma once
#include "nvim/garray_defs.h"
#include "nvim/memory_defs.h"
#include "nvim/reovim_garray_defs.h"
#include "nvim/highlight_group.h"
#include "nvim/reovim_window_defs.h"
#ifndef REOVIM_FWD_DECOR_PROVIDER_HOST
#define REOVIM_FWD_DECOR_PROVIDER_HOST
typedef struct ReovimDecorProviderHost ReovimDecorProviderHost;
extern const ReovimDecorProviderHost reovim_decor_provider_host;
#endif
struct ReovimMessageCoreHost;
typedef Dict ReovimHighlightDict;
typedef struct ReovimHighlightGroupHost {
 garray_T *groups;
 const int *normal_fg;
 const int *normal_bg;
 const color_name_table_T *colors;
 const int *include_none, *include_default, *include_link;
 int *normal_sp;
 int *normal_cterm_bg;
 bool *need_changed;
 char *const *background;
 int *user_attributes, *inactive_attributes;
 const struct ReovimHighlightCoreHost *core;
 const struct ReovimMessageCoreHost *messages;
} ReovimHighlightGroupHost;
extern const ReovimHighlightGroupHost reovim_highlight_group_host;
