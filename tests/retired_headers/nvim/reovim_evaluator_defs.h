#pragma once
typedef struct ReovimExpressionHost ReovimExpressionHost;
extern const ReovimExpressionHost reovim_expression_host;
#include "nvim/eval.h"
#include "nvim/eval/funcs.h"
#include "nvim/eval/userfunc.h"
#include "nvim/eval/window.h"
#include "nvim/eval/encode.h"
#include "nvim/channel_defs.h"
#include "nvim/autocmd_defs.h"
#include "nvim/regexp_defs.h"
#include "nvim/msgpack_rpc/packer.h"
#include "mpack/object.h"
typedef struct ReovimRandomState { uint32_t words[4]; bool initialized; } ReovimRandomState;
typedef struct ReovimContinuationHost ReovimContinuationHost;
typedef struct ReovimEvaluatorHost {
 const struct ReovimWindowHost *window_owner;
  const ReovimContinuationHost *continuation;
  const ReovimExpressionHost * expression;
  hashtab_T * compat_table;
  dict_T * global_dict;
  dict_T * vim_dict;
  int * script_id;
  const int * script_count;
  dict_T * (*script_dict)(int);
  void    (*resolve_context)(void);
  void    (*new_script)(int *);
  int script_anonymous;
  int script_lua;
  bool    (*autoload)(const char *, size_t, bool);
  const int * sandbox;
  const char * illvar;
  const char * fixed_var;
  const char * readonly_var;
  const char * sandbox_var;
  void    (*search_direction)(int);
  bool * no_hlsearch;
  void    (*redraw_some)(void);
  bool    (*command_sourcing)(const void *);
  bool    (*aborting)(void);
  const int * ignorecase;
  int * emsg_skip;
  int * textlock;
  const char * invexpr;
  const char * trailing_arg;
  const char * index_funcref;
  const char * index_float;
  const char * index_special;
  const char * stray_curly;
  char * (*expand_env)(const char *);
  int * emsg_off;
  evalarg_T * evaluate_context;
  const char * list_end;
  int    (*compare_string)(bool, const char *, const char *);
  char * * cpoptions;
  char * empty_option;
  const void *gc;
  const char * double_semicolon;
  const char * invarg;
  int * callback_depth;
  const int64_t * max_callback_depth;
  bool    (*lua_callback)(int);
  bool    (*lua_table)(const typval_T *);
  char * (*lua_register_table)(const typval_T *);
  const char * empty_func;
  const char * command_recursive;
  const EvalFuncDef * (*builtin)(const char *);
  const char * too_many_args;
  const char * too_few_args;
  bool * need_clear_eos;
  bool    (*lua_exists)(const char *);
  int    (*command_exists)(const char *);
  bool    (*autocmd_supported)(const char *);
  bool    (*autocmd_exists)(const char *);
  void    (*lua_eval)(const char *, size_t, typval_T *, typval_T *);
  const char * unknown_func;
  ReovimRandomState * random;
  char * (*function_completion)(void *, int);
  bool    (*command_lock)(const void *);
  void    (*item_lock)(typval_T *, int, bool, bool);
  const char * lock_unlock;
  bool    (*option_tty)(const char *);
  bool    (*option_type)(int, int);
  bool    (*option_func)(int);
  const char * unknown_option;
  const char * string_required;
  void * * current_buffer;
  void * * current_window;
  void * * current_tab;
  void * * last_tab;
  void * * first_window;
  void * (*value_buffer)(const typval_T *, bool);
  int    (*json_decode)(const char *, size_t, typval_T *);
  const char * list_argument;
  const char * list_blob_argument;
  void    (*parser_init)(mpack_parser_t *, uint32_t);
  int    (*unpack_value)(const char * *, size_t *, typval_T *);
  int    (*parse_value)(mpack_parser_t *, const char * *, size_t *);
  void    (*parser_error_free)(mpack_parser_t *);
  const char * list_dict_blob;
  const char * invalid_argument_value;
  const char * invalid_buffer_name;
  const char * buffer_not_loaded;
} ReovimEvaluatorHost;
extern const ReovimEvaluatorHost reovim_evaluator_host;
extern int reovim_callback_depth;
bool reovim_evaluator_command_sourcing(const void * a0);

extern void reovim_f_copy(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_flatten(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_flattennew(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_funcref(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_function(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_max(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_min(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_json_encode(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_match(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_matchend(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_matchlist(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_matchstr(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_matchstrpos(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_id(const ReovimEvaluatorHost *host, typval_T *argvars, typval_T *rettv);
