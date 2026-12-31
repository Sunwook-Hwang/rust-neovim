#pragma once
#include "nvim/reovim_input_buffer_defs.h"
#include "nvim/reovim_input_mapping_defs.h"
typedef struct {
 const ReovimInputBufferHost *buffers;
 const ReovimMappingHost *mappings;
 const int *no_zero_mapping;
 const int *paste, *language_remap;
 int *busy;
 const OptInt *maximum_depth;
 bool *collect;
 const int *did_error;
 bool *message_didout;
 int *message_row;
 const int *command_row;
 const int *error_silent;
 const char *recursive_error_text;
 uint32_t beep_flags;
} ReovimMappingReaderHost;
extern const ReovimMappingReaderHost reovim_mapping_reader_host;
int reovim_handle_mapping(int *,const bool *,int *,const ReovimMappingReaderHost *);
int reovim_using_script(const ReovimMappingReaderHost *);
void reovim_beep_flush(const ReovimMappingReaderHost *);
#include "nvim/reovim_os_input_defs.h"
typedef struct ReovimInsertUiHost ReovimInsertUiHost;
typedef struct ReovimReaderHost {
 const ReovimMappingReaderHost *mapping;
 const ReovimOsInputHost *os;
 const ReovimInsertUiHost *insert_ui;
 const int *normal_busy;
 bool *was_empty;
 const bool *autoindent,*mode_displayed;
 const int *timeout,*terminal_timeout;
 const OptInt *timeout_length,*terminal_timeout_length;
 const int *command_window;
 int *previous_normal_key;
 const bool *pending_exmode;
 bool *exmode;
 const int *lazy_redraw,*command_star,*show_mode;
 bool *redraw_command;
 size_t view_width,cursor_line_row,wrap;
 int show_columns;
} ReovimReaderHost;
extern const ReovimReaderHost reovim_reader_host;
int reovim_vgetorpeek(bool,const ReovimReaderHost *);
