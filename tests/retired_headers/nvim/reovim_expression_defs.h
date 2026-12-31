#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "nvim/eval/typval_defs.h"
typedef struct ReovimValueHost ReovimValueHost;
extern const ReovimValueHost reovim_value_host;
typedef struct ReovimExpressionHost {
  const ReovimValueHost *value;
  void (*argument_error)(const char *, int);
  void (*prefix_error)(const char *, int, const char *);
  bool (*float_check)(const typval_T *, double *);
  void (*internal_error)(const char *);
  void *(*realloc)(void *, size_t);
  char *(*string_alloc)(size_t);
  bool (*breaks)(int, int, int *);
  const int *arabic;
  const int *termbidi;
  const uint8_t *(*chartab)(void);
  int (*head_off)(const char *, const char *);
  int64_t (*line_count)(const void *);
  int64_t (*line_position)(const typval_T *);
  int *did_emsg;
  int (*copy_id)(void);
  void (*encode_write)(void *, const char *, size_t);
  int (*strnicmp)(const char *, const char *, size_t);
  int (*prefix_compare)(const char *, const char *, size_t);
  void (*init_seed)(uint32_t *);
  int (*lua_copy)(int);
  char *(*lua_string)(int, void *);
  void (*callback_format)(char *, size_t, const char *, const char *);
  bool (*callback_call)(Callback *, int, typval_T *, typval_T *);
  char *(*encode_echo)(typval_T *, size_t *);
  bool (*fixed_check)(uint8_t, const char *, size_t);
  typval_T *(*get_var)(int);
  void (*prepare_var)(int, typval_T *);
  void (*restore_var)(int, typval_T *);
  int (*evaluate)(const typval_T *, bool, typval_T *, int, typval_T *);
  int (*do_cmdline)(const char *);
  const int *called_emsg;
  const char *(*partial_name)(const void *);
} ReovimExpressionHost;
extern const ReovimExpressionHost reovim_expression_host;
void reovim_expression_seed(uint32_t *);
