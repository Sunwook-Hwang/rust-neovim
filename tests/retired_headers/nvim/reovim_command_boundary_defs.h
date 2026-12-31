#pragma once
#include "nvim/reovim_options_defs.h"
typedef struct {
 const ReovimOptionHost *base;
 void *line;
 const unsigned *prompt_sequence;
 const int *preview_buffer;
 const int *preview_namespace;
 const char *lock_error;
 const char *window_lock_error;
 bool *was_drawn;
 void (*hide)(Integer,bool);
 void (*block_hide)(void);
 void (*free_array)(Array);
 bool (*apply_event)(int,const char *,const char *,bool,void *);
 bool (*popup_ui)(void);
 void *const *command_window;
 uint32_t wildmenu_popup;
 size_t expansion_size;
} ReovimCommandBoundaryHost;
extern const ReovimCommandBoundaryHost reovim_command_boundary_host;
