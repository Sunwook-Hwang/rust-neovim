#pragma once
#include "nvim/reovim_screen_defs.h"
#include "nvim/statusline_defs.h"
#include "nvim/reovim_storage_buffer_defs.h"
typedef struct ReovimDigraphHost ReovimDigraphHost;
typedef struct {
 size_t capacity;
 stl_item_t *items;
 int *groups;
 stl_hlrec_t *highlights;
 StlClickRecord *clicks;
 int *separators;
 int current;
} ReovimBuilderState;
typedef struct { int minimum, maximum; bool zero_pad; } ReovimItemPrefix;
typedef struct {
 char *text;
 int number, base, minimum, maximum, fold_sign;
 unsigned char option;
 bool flag, fillable, left_number, zero_pad;
} ReovimItemValue;
typedef struct ReovimStatusHost {
 const ReovimWindowHost *windows;
 const ReovimScreenHost *screen;
 bool *status_busy, *winbar_busy, *custom_busy;
 const int *wildmenu_showing;
 char *name_buffer;
 size_t name_capacity;
 int virtual_line_variable, line_variable, relative_line_variable;
 bool *render_busy;
 char *const *tabline, *const *statusline, *const *ruler_format;
 bool *external_ruler;
 size_t winbar_character;
 int option_indices[4], groups[4];
 void *message_view;
 int  (*global_attribute)(int);
 ReovimBuilderState *builder;
 bool *redraw_forbidden, *typed_key;
 const int *message_error_count;
 const void *lines;
 const char *allowed_items;
 int *ruler_column_drawn;

 bool *redraw_tabline;
 const int *terminal_colors;
 int tab_groups[3];
 const char *showcmd_buffer;
 const ReovimStorageBufferHost *storage_buffer;
 const ReovimDigraphHost *digraph;
 unsigned path_flags;
 int  (*path_alpha)(int);
 const char *line_number_format;
 const struct ReovimMessageCoreHost *messages;
 const struct ReovimSignHost *signs;
} ReovimStatusHost;
extern const ReovimStatusHost reovim_status_host;
