#pragma once
struct ReovimSearchHost;
typedef struct ReovimClipboardHost ReovimClipboardHost;
typedef struct ReovimRegisterControllerHost ReovimRegisterControllerHost;
typedef struct ReovimRegisterPutHost ReovimRegisterPutHost;
#include "nvim/reovim_input_defs.h"
#include "nvim/register_defs.h"
#include "nvim/reovim_value_defs.h"
#include "nvim/reovim_options_defs.h"
#include "nvim/reovim_input_buffer_defs.h"
typedef struct ReovimRegisterHost {
 const ReovimInputHost *input;
 yankreg_T *registers, **previous, *empty;
 char **expression;
 int *expression_depth;
 const ReovimClipboardHost *clipboard;
 win_T *const *current_window;
 size_t alternate_number_offset, buffer_number_offset;
 const ReovimValueHost *values;
 const ReovimArrayHost *arrays;
 const ReovimInputBufferHost *buffers;
 int *restart_edit;
 const ReovimOptionHost *options;
 int *last_executed;
 char *const *last_command;
 char **new_command;
 const bool *visual_active;
 int *executing;
 bool *pending_execution_end;
 int *recording, *recorded, *recording_name;
 const OptInt *command_height;
 int recording_events[3];
 buf_T *const *current_buffer;
 size_t filename_offset;
 const ReovimRegisterPutHost *put_host;
 size_t operator_register_offset;
 const ReovimRegisterControllerHost *controller;
 const struct ReovimSearchHost *search_owner;
 const char *missing_buffer_format,*multiline_error_text,*execution_error_texts[4];
} ReovimRegisterHost;
extern const ReovimRegisterHost reovim_register_host;
