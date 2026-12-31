#pragma once
#include "nvim/ex_docmd.h"
#ifndef REOVIM_FWD_MENU_EXECUTION_HOST
#define REOVIM_FWD_MENU_EXECUTION_HOST
typedef struct ReovimMenuExecutionHost ReovimMenuExecutionHost;
extern const ReovimMenuExecutionHost reovim_menu_execution_host;
#endif
#include "nvim/reovim_screen_defs.h"
#include "nvim/reovim_storage_buffer_defs.h"
#include "nvim/eval_defs.h"
#include "nvim/reovim_file_edit_defs.h"
#include <utf8proc.h>
#include "nvim/reovim_input_complete_defs.h"
#ifndef REOVIM_FWD_FUZZY_HOST
#define REOVIM_FWD_FUZZY_HOST
typedef struct ReovimFuzzyHost ReovimFuzzyHost;
extern const ReovimFuzzyHost reovim_fuzzy_host;
#endif
#include "nvim/reovim_command_boundary_defs.h"
#include "nvim/popupmenu.h"
#include "nvim/reovim_grid_defs.h"
#include "nvim/reovim_ui_defs.h"
#include "nvim/reovim_compositor_defs.h"
typedef struct {
 pumitem_T *array;
 int size,selected,first,height,width,base_width,kind_width,extra_width,scrollbar;
 bool rightleft;
 int anchor_grid,row,col,window_row_offset,window_col_offset,left_col,right_col;
 bool above,visible,drawn,external,invalid;
} ReovimPumState;
typedef struct { bool active;int item;bool insert,finish; } ReovimPumWant;
typedef struct ReovimPumHost {
 const struct ReovimMouseHost *mouse;
 ReovimPumState *state;
 const ReovimMenuExecutionHost *menu_execution;size_t exarg_size;
 const ReovimCompleteHost *completion;const ReovimCommandBoundaryHost *command;const ReovimFuzzyHost *fuzzy;
 int text_highlights[4];unsigned fuzzy_flag;int case_fold;
 utf8proc_ssize_t (*decompose)(utf8proc_int32_t,utf8proc_int32_t *,utf8proc_ssize_t,utf8proc_option_t,int *);
ReovimPumWant *want;ScreenGrid *grid;
 const ReovimGridHost *grids;const ReovimUiHost *ui;const ReovimCompositorHost *compositor;
 const int *rows,*mouse_grid,*mouse_row,*mouse_col;
 void (*float_position)(Integer,Window,String,Integer,Float,Float,Boolean,Integer,Integer,Integer,Integer);
 const OptInt *maximum_height,*minimum_width,*maximum_width;
 const int *mode;int command_mode;const int *command_row,*columns;
 size_t window_cline[2];
 const char *const *border_names;const unsigned *alignment;bool *redraw;
 void (*popup_hide)(void);void (*close_grid)(Integer);void (*destroy_grid)(Integer);
 
 const ReovimScreenHost *screen;win_T *const *command_window;
 void (*popup_show)(Array,Integer,Integer,Integer,Integer);void (*popup_select)(Integer);
 int popup_zindex[2];
 size_t preview_buffer[2];int *textlock;size_t preview_width_offsets[3];
 void (*buffer_set_lines)(uint64_t,Buffer,Integer,Integer,Boolean,Array,Arena *,Error *);
 void (*free_array)(Array);
 void (*block_autocmds)(void);void (*unblock_autocmds)(void);int *no_undo_sync;size_t window_fixed_buffer;int redraw_not_valid;
 const bool *visual_select,*finish_operator;const int *mouse_events;
 void (*option_event)(String,Object);int keys[11];
 const ReovimStorageBufferHost *storage_buffer;const ReovimFileEditHost *file_edit;
 unsigned preview_flags[2];int *tag_preview;const OptInt *preview_height;const struct ReovimPrintingHost *printing;
 int scratch_options[5],local_option,redraw_some_valid;
 int render_highlights[9];size_t truncation[2],border_shadow,border_attributes;const OptInt *popup_blend;
 char *(*text_alloc)(size_t);
} ReovimPumHost;
extern const ReovimPumHost reovim_pum_host;
extern const ReovimUiHost reovim_ui_host;
extern const ReovimCompositorHost reovim_compositor_host;
void reovim_grid_grid_free(ScreenGrid *,const ReovimGridHost *);
void reovim_pum_compute_size(const ReovimPumHost *);
void reovim_pum_compute_vertical_placement(int,win_T *,int,int,int,int,const ReovimPumHost *);
bool reovim_pum_set_width_aligned(int,int,const ReovimPumHost *);
void reovim_pum_compute_horizontal_placement(win_T *,int,int,const ReovimPumHost *);
int reovim_pum_border_width(const ReovimPumHost *);
void reovim_pum_align_order(int *,const ReovimPumHost *);
char *reovim_pum_get_item(int,int,const ReovimPumHost *);
int reovim_pum_user_attr_combine(int,int,int,const ReovimPumHost *);
void reovim_pum_check_clear(const ReovimPumHost *);
void reovim_pum_undisplay(bool,const ReovimPumHost *);
void reovim_pum_clear(const ReovimPumHost *);
bool reovim_pum_visible(const ReovimPumHost *);
bool reovim_pum_drawn(const ReovimPumHost *);
void reovim_pum_invalidate(const ReovimPumHost *);
void reovim_pum_recompose(const ReovimPumHost *);
void reovim_pum_ext_select_item(int,bool,bool,const ReovimPumHost *);
int reovim_pum_get_height(const ReovimPumHost *);

void reovim_pum_position_at_mouse(int,const ReovimPumHost *);
void reovim_pum_select_mouse_pos(const ReovimPumHost *);
void reovim_pum_ui_flush(const ReovimPumHost *);

void reovim_pum_grid_puts_with_attrs(int,int,const char *,int,const int *,const ReovimPumHost *);
int reovim_grid_grid_line_puts(int,const char *,int,int,const ReovimGridHost *);

void reovim_pum_set_event_info(dict_T *,const ReovimPumHost *);

int *reovim_pum_compute_text_attrs(char *,int,int,const ReovimPumHost *);

void reovim_pum_execute_menu(vimmenu_T *,int,void *,void *,const ReovimPumHost *);

bool reovim_pum_adjust_info_position(win_T *,int,void *,const ReovimPumHost *);

void reovim_pum_display(pumitem_T *,int,int,bool,int,void *,const ReovimPumHost *);

void reovim_pum_preview_set_text(win_T *,char *,linenr_T *,int *,const ReovimPumHost *);

win_T *reovim_pum_set_info(int,char *,void *,const ReovimPumHost *);

void reovim_pum_show_popupmenu(vimmenu_T *,void *,void *,void *,const ReovimPumHost *);
void reovim_pum_make_popup(const char *,int,void *,void *,void *,const ReovimPumHost *);

bool reovim_pum_set_selected(int,int,void *,const ReovimPumHost *);

void reovim_pum_redraw(void *,const ReovimPumHost *);
