#pragma once
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/eval/typval_encode.h"
typedef struct {
  int * recurse;
  int recursion_limit;
  int * copy_recurse;
  int invalid_option;
  bool (*option_hidden)(int);
  sctx_T * script_context;
  sctx_T (*window_context)(const void *);
  char * (*window_expression)(const void *, bool);
  void (*empty_object)(void *);
  void (*list_object)(typval_T *, void *);
  void (*string_object)(const char *, void *);
} ReovimParserHost;
extern const ReovimParserHost reovim_parser_host;
typedef struct {
  const int * indices;
  void (*unset_env)(const char *);
  void (*set_env)(const char *, const char *);
  char * * redir_name;
  lval_T * * redir_value;
  char * * redir_end;
  garray_T * redir_array;
  char * * prefix_buffer;
  size_t * prefix_capacity;
} ReovimVariableHost;
extern const ReovimVariableHost reovim_variable_host;
typedef struct {
  garray_T * arguments;
  bool (*testing)(void);
} ReovimUserHost;
extern const ReovimUserHost reovim_user_host;
typedef struct {
  bool * echo_error;
  const list_T * (*msgpack_string)(void);
  void (*json_error)(int, int, const char *);
  const MPConvStackVal * (*stack)(const void *, size_t *);
  const char * (*path)(int, int, const char *);
  const list_T *const *types;
} ReovimCodecHost;
extern const ReovimCodecHost reovim_codec_host;
struct ReovimContinuationHost {
  const ReovimParserHost *parser;
  const ReovimVariableHost *variable;
  const ReovimUserHost *user;
  const ReovimCodecHost *codec;
};
extern const ReovimContinuationHost reovim_continuation_host;
int reovim_eval7(const ReovimEvaluatorHost *, char **arg, typval_T *rettv, evalarg_T *const evalarg, bool want_string);
int reovim_eval_func(const ReovimEvaluatorHost *, char **const arg, evalarg_T *const evalarg, char *const name,
                     const int name_len, typval_T *const rettv, const int flags,
                     typval_T *const basetv);
int reovim_eval_lambda(const ReovimEvaluatorHost *, char **const arg, typval_T *const rettv, evalarg_T *const evalarg,
                       const bool verbose);
int reovim_eval_lit_dict(const ReovimEvaluatorHost *, char **arg, typval_T *rettv, evalarg_T *const evalarg);
int reovim_eval_string(const ReovimEvaluatorHost *, char **arg, typval_T *rettv, bool evaluate, bool interpolate);
const char * reovim_find_option_var_end(const ReovimEvaluatorHost *, const char **const arg, OptIndex *const opt_idxp,
                                int *const opt_flags);
int reovim_eval_option(const ReovimEvaluatorHost *, const char **const arg, typval_T *const rettv, const bool evaluate);
int reovim_eval_index(const ReovimEvaluatorHost *, char **arg, typval_T *rettv, evalarg_T *const evalarg, bool verbose);
int reovim_eval_index_inner(const ReovimEvaluatorHost *, typval_T *rettv, bool is_range, typval_T *var1, typval_T *var2,
                            bool exclusive, const char *key, ptrdiff_t keylen, bool verbose);
int reovim_handle_subscript(const ReovimEvaluatorHost *, const char **const arg, typval_T *rettv, evalarg_T *const evalarg,
                     bool verbose);
void reovim_set_selfdict(const ReovimEvaluatorHost *, typval_T *const rettv, dict_T *const selfdict);
int reovim_var_item_copy(const ReovimEvaluatorHost *, const vimconv_T *const conv, typval_T *const from, typval_T *const to,
                  const bool deep, const int copyID);
const char * reovim_skip_luafunc_name(const ReovimEvaluatorHost *, const char *p);
int reovim_check_luafunc_name(const ReovimEvaluatorHost *, const char *const str, const bool paren);
var_flavour_T reovim_var_flavour(const ReovimEvaluatorHost *, char *varname);
dict_T * reovim_get_v_event(const ReovimEvaluatorHost *, save_v_event_T *sve);
void reovim_restore_v_event(const ReovimEvaluatorHost *, dict_T *v_event, save_v_event_T *sve);
typval_T * reovim_eval_expr_ext(const ReovimEvaluatorHost *, char *arg, exarg_T *eap, const bool use_simple_function);
void * reovim_call_func_retstr(const ReovimEvaluatorHost *, const char *const func, int argc, typval_T *argv);
void * reovim_call_func_retlist(const ReovimEvaluatorHost *, const char *func, int argc, typval_T *argv);
int reovim_buf_byteidx_to_charidx(const ReovimEvaluatorHost *, buf_T *buf, linenr_T lnum, int byteidx);
int reovim_buf_charidx_to_byteidx(const ReovimEvaluatorHost *, buf_T *buf, linenr_T lnum, int charidx);
char * reovim_typval_tostring(const ReovimEvaluatorHost *, typval_T *arg, bool quotes);
void reovim_var_set_global(const ReovimEvaluatorHost *, const char *const name, typval_T vartv);
char * reovim_eval_one_expr_in_str(const ReovimEvaluatorHost *, char *p, garray_T *gap, bool evaluate);
char * reovim_eval_all_expr_in_str(const ReovimEvaluatorHost *, char *str);
char * reovim_ex_let_env(const ReovimEvaluatorHost *, char *arg, typval_T *const tv, const bool is_const,
                        const char *const endchars, const char *const op);
char * reovim_ex_let_register(const ReovimEvaluatorHost *, char *arg, typval_T *const tv, const bool is_const,
                             const char *const endchars, const char *const op);
int reovim_do_unlet_var(const ReovimEvaluatorHost *, lval_T *lp, char *name_end, exarg_T *eap, int deep);
int reovim_do_unlet(const ReovimEvaluatorHost *, const char *const name, const size_t name_len, const bool forceit);
void reovim_set_reg_var(const ReovimEvaluatorHost *, int c);
char * reovim_v_exception(const ReovimEvaluatorHost *, char *oldval);
char * reovim_v_throwpoint(const ReovimEvaluatorHost *, char *oldval);
void reovim_set_vcount(const ReovimEvaluatorHost *, int64_t count, int64_t count1, bool set_prevcount);
bool reovim_var_exists(const ReovimEvaluatorHost *, const char *var);
int reovim_var_redir_start(const ReovimEvaluatorHost *, char *name, bool append);
void reovim_var_redir_str(const ReovimEvaluatorHost *, const char *value, int value_len);
void reovim_var_redir_stop(const ReovimEvaluatorHost *);
char * reovim_cat_prefix_varname(const ReovimEvaluatorHost *, int prefix, const char *name);
bool reovim_builtin_function(const ReovimEvaluatorHost *, const char *name, int len);
int reovim_eval_fname_script(const ReovimEvaluatorHost *, const char *const p);
char * reovim_fname_trans_sid(const ReovimEvaluatorHost *, const char *const name, char *const fname_buf, char **const tofree,
                             int *const error);
int reovim_get_func_arity(const ReovimEvaluatorHost *, const char *name, int *required, int *optional, bool *varargs);
char * reovim_deref_func_name(const ReovimEvaluatorHost *, const char *name, int *lenp, partial_T **const partialp, bool no_autoload,
                      bool *found_var);
int reovim_func_call(const ReovimEvaluatorHost *, char *name, typval_T *args, partial_T *partial, dict_T *selfdict, typval_T *rettv);
int reovim_get_func_arguments(const ReovimEvaluatorHost *, char **arg, evalarg_T *const evalarg, int partial_argc,
                              typval_T *argvars, int *argcount);
int reovim_get_func_tv(const ReovimEvaluatorHost *, const char *name, int len, typval_T *rettv, char **arg, evalarg_T *const evalarg,
                funcexe_T *funcexe);
void reovim_encode_list_write(const ReovimEvaluatorHost *, void *const data, const char *const buf, const size_t len);
ListReaderState reovim_encode_init_lrstate(const ReovimEvaluatorHost *, const list_T *const list);
int reovim_encode_read_from_list(const ReovimEvaluatorHost *, ListReaderState *const state, char *const buf, const size_t nbuf,
                          size_t *const read_bytes);
bool reovim_encode_vim_list_to_buf(const ReovimEvaluatorHost *, const list_T *const list, size_t *const ret_len, char **const ret_buf);
char * reovim_encode_tv2string(const ReovimEvaluatorHost *, typval_T *tv, size_t *len);
char * reovim_encode_tv2echo(const ReovimEvaluatorHost *, typval_T *tv, size_t *len);
char * reovim_encode_tv2json(const ReovimEvaluatorHost *, typval_T *tv, size_t *len);
bool reovim_encode_check_json_key(const ReovimEvaluatorHost *, const typval_T *const tv);
int reovim_convert_to_json_string(const ReovimEvaluatorHost *, garray_T *const gap, const char *const buf,
                                         const size_t len);
int reovim_conv_error(const ReovimEvaluatorHost *, const char *const msg, const MPConvStack *const mpstack,
                      const char *const objname);
char * reovim_eval_to_string_safe(const ReovimEvaluatorHost *, char *arg, const bool use_sandbox, const bool use_simple_function);
int reovim_eval_foldexpr(const ReovimEvaluatorHost *, win_T *wp, int *cp);
void reovim_eval_foldtext(const ReovimEvaluatorHost *, const void *, void *);
char * reovim_do_string_sub(const ReovimEvaluatorHost *, char *str, size_t len, char *pat, char *sub, typval_T *expr, const char *flags,
                    size_t *ret_len);

extern int reovim_eval_method(const ReovimEvaluatorHost *,char **,typval_T *,evalarg_T *,bool);
extern void reovim_f_slice(const ReovimEvaluatorHost *,typval_T *,typval_T *);
