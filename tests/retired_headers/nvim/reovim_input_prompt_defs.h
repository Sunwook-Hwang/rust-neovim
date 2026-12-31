#pragma once
#include "nvim/reovim_os_input_defs.h"
#include "nvim/reovim_options_defs.h"
#include "nvim/reovim_allocation_defs.h"
typedef struct ReovimPromptInputHost {
 const ReovimInputBufferHost *buffers;const ReovimOsInputHost *os;
 int *no_wait;int *command_row;
 const char *(*translate)(const char *);
} ReovimPromptInputHost;
extern const ReovimPromptInputHost reovim_prompt_input_host;
int reovim_ask_yesno(const char *,const ReovimPromptInputHost *);
int reovim_get_keystroke(MultiQueue *,const ReovimPromptInputHost *);
int reovim_prompt_for_input(char *,int,bool,bool *,const ReovimPromptInputHost *);
