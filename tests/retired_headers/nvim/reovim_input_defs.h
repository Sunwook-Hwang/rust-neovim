#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "nvim/cmdhist.h"
#include "nvim/regexp_defs.h"
typedef struct {
 histentry_T **history;
 int *indices, *numbers, *length;
 const int64_t *option_length;
 int *last_mapping_tick;
 const int *mapping_tick, *command_flags;
 char **history_names;
 size_t expansion_buffer;
 Timestamp (*time)(void);
 int (*compare_folded)(const char *, const char *, size_t);
 void (*free_regex)(regprog_T *);
 size_t ex_argument;
 const bool *interrupted;
 const int *columns;
 char *io_buffer;
 size_t io_capacity;
 const char *zero_history_message, *trailing_error, *large_value_error;
 int (*history_row)(int,int);
 const struct ReovimMessageCoreHost *messages;
 const struct ReovimWriteHost *security;
} ReovimInputHost;
extern const ReovimInputHost reovim_input_host;

int reovim_history_length(const ReovimInputHost *);
histentry_T *reovim_history_table(int,const ReovimInputHost *);
void reovim_history_set_table(int,histentry_T *,const ReovimInputHost *);
int *reovim_history_index_pointer(int,const ReovimInputHost *),*reovim_history_number_pointer(int,const ReovimInputHost *);
