#pragma once
#include "nvim/cursor_shape.h"
#include "nvim/reovim_text_defs.h"
#include "nvim/reovim_highlight_group_boundary_defs.h"
#include "nvim/reovim_command_boundary_defs.h"
#include "nvim/reovim_ui_defs.h"
#ifndef REOVIM_FWD_DECORATION_HOST
#define REOVIM_FWD_DECORATION_HOST
typedef struct ReovimDecorationHost ReovimDecorationHost;
extern const ReovimDecorationHost reovim_decoration_host;
#endif
#include "nvim/reovim_options_defs.h"
typedef struct ReovimCursorShapeHost {
 cursorentry_T *table;char *const *option;const int *state;
 const bool *finish_operator,*visual;char *const *selection;
 const ReovimTextHost *text;const ReovimHighlightGroupBoundaryHost *groups;
 const ReovimCommandBoundaryHost *commandline;const ReovimUiHost *ui;
 const ReovimDecorationHost *decorations;const ReovimOptionHost *options;
 void (*unknown_mode)(const char *);
} ReovimCursorShapeHost;
extern const ReovimCursorShapeHost reovim_cursor_shape_host;
