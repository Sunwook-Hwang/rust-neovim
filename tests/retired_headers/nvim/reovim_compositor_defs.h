#pragma once
#include "nvim/reovim_window_defs.h"
#include "nvim/ui_defs.h"
#include "klib/kvec.h"
struct ReovimUiHost;
struct ReovimGridHost;
struct ReovimHighlightGroupHost;
typedef kvec_t(ScreenGrid *) ReovimLayers;
typedef struct ReovimCompositorHost {
 const ReovimWindowHost *windows;
 ReovimLayers *layers;
 ScreenGrid **current, *default_grid, *message_grid;
 int *composed_uis;
 bool *screen_valid;
 int *message_row;
 bool *message_scrolled;
 int *separator_row;
 schar_T *separator_char;
 size_t *buffer_size;
 schar_T **chars;
 sattr_T **attrs;
 const int *rows, *columns;
 const unsigned *debug_flags;
 const OptInt *write_delay;
 const int *debug_normal, *debug_clear, *debug_composed, *debug_recompose;
 const struct ReovimUiHost *ui;
 const struct ReovimHighlightGroupHost *groups;
 const struct ReovimGridHost *grids;
} ReovimCompositorHost;
