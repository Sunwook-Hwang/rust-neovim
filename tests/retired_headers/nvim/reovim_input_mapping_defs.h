#pragma once
#include <stdbool.h>
#include <stddef.h>
#include "nvim/reovim_input_defs.h"
#include "nvim/reovim_garray_defs.h"
#include "nvim/reovim_options_defs.h"
#include "nvim/reovim_keycodes_defs.h"
#include "nvim/reovim_expression_defs.h"
#include "nvim/reovim_input_buffer_defs.h"
#include "nvim/mapping_defs.h"
#include "utf8proc.h"
typedef struct {
 const ReovimInputHost *input;
 const ReovimArrayHost *arrays;
 const ReovimOptionHost *options;
 const ReovimKeyHost *keys;
 char *const *compatibility;
 const sctx_T *current_script;
 int *mapped_control_c;
 size_t buffer_control_c;
 int *expansion_modes;
 bool *expansion_abbreviation, *expansion_local;
 size_t expansion_context_offset, expansion_pattern_offset;
 int command_map, command_unmap, expansion_nothing, expansion_mappings;
 bool *no_abbreviation;
 const int *message_column, *message_silent;
 const OptInt *verbose;
 int special_highlight;
 mapblock_T **global_maps, **global_abbreviation;
 buf_T *const *current_buffer;
 size_t buffer_maps, buffer_abbreviation;
 garray_T *language_array;
 uint8_t *language_characters;
 char *const *language_option;
 const int *arabic_shape, *terminal_bidi;
 utf8proc_bool (*grapheme_break)(utf8proc_int32_t,utf8proc_int32_t,utf8proc_int32_t *);
 size_t buffer_handle;
 const char *invalid_argument, *no_mapping[2];
 const ReovimExpressionHost *expression_host;
 size_t function_flags, function_lua;
 const char *missing_entries;
 const ReovimInputBufferHost *buffers;
 int *expression_lock;
 int *message_row;
 const char *api_exists_errors[4];
 uint64_t callback_present, description_present;
 const struct ReovimMessageHost *evaluation_messages;
 char *dictionary_number_buffer;
 const char *illegal_mode_format;
} ReovimMappingHost;
extern const ReovimMappingHost reovim_mapping_host;

typedef struct {
 const ReovimMappingHost *mapping;int *secure;
} ReovimMappingEntryHost;
extern const ReovimMappingEntryHost reovim_mapping_entry_host;
void reovim_mapping_add(char *,char *,int,bool,const ReovimMappingHost *);
void reovim_mapping_clear(char *,char *,int,int,const ReovimMappingHost *);
void reovim_mapping_ex(exarg_T *,int,const ReovimMappingEntryHost *);
