#pragma once
struct ReovimStorageLifecycleHost;
struct ReovimExDisplayHost;
typedef struct ReovimPromptInputHost ReovimPromptInputHost;
typedef struct ReovimReaderHost ReovimReaderHost;
#include <stdbool.h>
#include <stddef.h>
#include <stdio.h>
#include "nvim/reovim_input_defs.h"
#include "nvim/reovim_input_complete_defs.h"
#include "nvim/reovim_input_state_defs.h"
#include "nvim/reovim_keycodes_defs.h"
#include "nvim/getchar_defs.h"
#include "nvim/pos_defs.h"
#include "nvim/normal_defs.h"
#include "nvim/os/fileio_defs.h"
typedef struct ReovimInputBufferHost {
 const struct ReovimMouseHost *mouse;
 const ReovimPromptInputHost *prompt;
 const ReovimInputHost *input;
 const ReovimStateHost *state;
 const ReovimKeyHost *keys;
 buffheader_T *redo, *old_redo, *recorded, *read_one, *read_two;
 bool *blocked_redo;
 size_t *last_recorded;
 const int *restart_edit;
 buffblock_T **redo_block;
 uint8_t **redo_pointer;
 bool *command_silent;
 pos_T *visual;
 win_T *const *current_window;
 size_t window_cursor;
 bool *visual_active, *visual_select;
 int *visual_reselect;
 bool *redo_visual_busy;
 typebuf_T *type_buffer;
 uint8_t *initial_bytes, *initial_noremap;
 int initial_length, max_mapping;
 bool *filled;
 const int *key_noremap;
 const bool *key_typed;
 size_t *on_key_ignore;
 int *noflush_character, *old_character, *old_modifiers;
 const int *old_stuffed, *current_script;
 typebuf_T *saved_typebuffers;
 const char *complex_error;
 
 void *recording_state;
 const int *recording_register;
 bool *debug_message;
 int *mapping_tick;
 const bool *arrow_used;
 int *script_count;
 FILE *const *script_output;
 const int64_t *update_count;
 const int *fsync;
 int *executing_register;
 bool *pending_register_end;
 const bool *collect_allowed, *disable_available;
 int *no_mapping, *old_mouse_grid, *old_mouse_row, *old_mouse_column;
 const int *mouse_grid, *mouse_row, *mouse_column, *modifiers, *key_stuffed;
 int ignored_keys[4];
 void (*on_key_append)(const char *,size_t);
 const ReovimReaderHost *reader;
 const ReovimCompleteHost *completion;
 int maximum_scripts;
 const bool *ignore_script;
 void *script_files;
 size_t script_file_stride;
 char *name_buffer;
 int name_capacity;
 int read_only, nonblocking;
 const char *nesting_error;
 void (*stdin_error)(const char *,int);
 int *message_scroll;
 int command_keys[2];
 const char *command_errors[2];
 const int *no_reduce;
 int *original_character, *original_modifiers;
 const int *show_commands, *message_silent;
 void *show_command_state;
 uint64_t internal_call_mask;
 int paste_keys[3];
 LuaRef *repeat_lua;
 bool *input_error_flags[2];
 const bool *want_collect;
 size_t *last_get_recorded;
 int *allow_keys;
 int modifier_flags[3], key_aliases[26][2], home_keys[5], end_keys[5];
 size_t *on_key_size;
 char **on_key_bytes;
 void (*reset_on_key)(void);
 const int *called_error;
 const int *message_position[2];
 int mouse_variables[4];
 size_t window_mouse_offsets[2];
 const struct ReovimStorageLifecycleHost *storage_lifecycle;
 const struct ReovimExDisplayHost *display_owner;
 const char *(*system_error)(int);
 const char *open_error_format,*invalid_number_format,*invalid_cursor_format;
} ReovimInputBufferHost;
extern const ReovimInputBufferHost reovim_input_buffer_host;
