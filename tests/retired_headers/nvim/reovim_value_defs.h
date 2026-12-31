#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "nvim/eval/typval_defs.h"
#include "nvim/reovim_garray_defs.h"
// Field order matches the Rust ValueHost; ABI driver checks sizes and offsets.
typedef struct ReovimValueHost {
  const ReovimArrayHost * array;
  void * (*malloc)(size_t);
  void * (*calloc)(size_t, size_t);
  void (*free)(void *);
  void (*clear)(typval_T *);
  void (*func_ref)(const char *);
  void (*func_unref)(const char *);
  void (*partial_unref)(void *);
  void (*clear_lua)(int *);
  void (*message)(const char *);
  void (*number_error)(const char *, int64_t);
  void (*string_error)(const char *, const char *);
  const char * (*string)(const typval_T *, char *, bool);
  void (*format_float)(char *, double);
  const char *const * num_errors;
  const char *const * str_errors;
  const char * intern_error;
  const char * list_index_error;
  bool (*lock)(int, const char *, size_t);
  int (*mod_op)(typval_T *, const typval_T *, const char *);
  void (*breakcheck)(void);
  int (*hash_add)(hashtab_T *, const char *);
  void (*hash_unlock)(hashtab_T *);
  void (*hash_clear)(hashtab_T *);
  bool (*readonly)(uint8_t, const char *, size_t);
  const char * (*translate_text)(const char *);
  int (*check_arg)(typval_T *, int, int);
  const char * empty;
  list_T * * gc_list;
  dict_T * * gc_dict;
  const bool * in_free;
  const bool * got_int;
  const char * removed;
  int lua_noref;
} ReovimValueHost;

extern const ReovimValueHost reovim_value_host;
