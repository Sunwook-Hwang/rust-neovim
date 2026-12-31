#pragma once
#include "nvim/highlight_defs.h"
_Static_assert(sizeof(hlf_T) == sizeof(int32_t), "Rust highlight enum storage must be 32 bits");
#include "nvim/reovim_window_defs.h"
#include "nvim/decoration.h"
#ifndef REOVIM_FWD_DECORATION_HOST
#define REOVIM_FWD_DECORATION_HOST
typedef struct ReovimDecorationHost ReovimDecorationHost;
extern const ReovimDecorationHost reovim_decoration_host;
#endif
#include "nvim/fold_defs.h"
#include "nvim/reovim_highlight_group_defs.h"
#include "nvim/reovim_syntax_defs.h"
typedef struct {
 int index, row, start_row, line, modified_top, modified_bottom;
 int top_end, middle_start, middle_end, bottom_start, bottom_scroll_start, syntax_last, did_update;
 bool scrolled_down, scrolled_for_modification, top_to_modification, eof, did_line;
} ReovimUpdateRows;
struct ReovimMessageCoreHost;
struct ReovimStatusHost;
typedef struct ReovimScreenHost {
 
 bool *interrupted;

 const unsigned *display_flags;
 
 const int *dollar_column;
 

 const ReovimWindowHost *windows;

 int *must_redraw;
 const int *ruler;
 bool *redraw_cmdline;
 const bool *redraw_tabline;

 const ReovimDecorationHost *decorations;
 const int *state;

 int *ruler_column;
 const int *showcmd;
 char *const *showcmd_location;
 const int *columns;

 const GridView *default_view;
 char *const *compatibility;

 int *message_row, *message_col;
 
 ScreenGrid *default_grid, *message_grid;
 const int *rows;

 void **tab_click_definitions;
 size_t *tab_click_count;

 const bool *updating_screen;

 int *redrawing_disabled;

 const ReovimHighlightGroupHost *highlights;
 const ReovimSyntaxHost *syntax;
 const ReovimDecorProviderHost *providers;

 const int *visual_mode;
 const int *show_mode_option;
 char *const *edit_submode;

 const struct ReovimMessageCoreHost *messages;
 const struct ReovimStatusHost *status;
 const int *lazyredraw;
 const bool *do_redraw;

} ReovimScreenHost;
extern const ReovimScreenHost reovim_screen_host;
