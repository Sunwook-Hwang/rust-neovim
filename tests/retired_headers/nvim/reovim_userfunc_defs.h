#pragma once
#include "nvim/eval/userfunc.h"
#include "nvim/ex_eval_defs.h"
#include "nvim/ex_cmds_defs.h"
#include "nvim/getchar_defs.h"
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/reovim_value_defs.h"
#include "nvim/reovim_text_defs.h"
#include "nvim/reovim_lvalue_defs.h"
#include "nvim/reovim_gc_defs.h"
#include "nvim/reovim_hashtab_defs.h"
typedef struct { size_t done; int changed; hashitem_T *item; } ReovimUserCompletionCursor;
typedef struct {
 bool (*command_ui)(void); void (*block_leave)(void);
 int *command_row; const int *message_row; int *number;
 int (*path_compare)(const char *,const char *);
 void (*lua_context)(sctx_T *);
} ReovimUserDefinitionHost;
typedef struct {
 int *depth; const OptInt *max_depth; int *nesting, *redraw_disabled;
 const int *try_level; int *no_wait;
 void (*save_search)(void), (*restore_search)(void);
 bool (*completion)(void);
 void (*save_redo)(save_redo_T *), (*restore_redo)(save_redo_T *);
 void (*stack_push)(ufunc_T *,linenr_T); void (*stack_pop)(void);
 int (*stack_length)(void); void (*stack_check)(int);
 const char *(*source_name)(void);
 void (*verbose_enter)(void), (*verbose_leave)(void);
 void (*print_message)(int,const char *,int64_t);
 int (*string_cells)(const char *);
 void (*truncate)(const char *,char *,int,int);
 bool (*profile_match)(char *);
 proftime_T (*profile_start)(void); proftime_T (*profile_end)(proftime_T);
 proftime_T (*profile_sub_wait)(proftime_T,proftime_T);
 void (*script_save)(proftime_T *); void (*script_restore)(const proftime_T *);
 void (*run_lines)(funccall_T *);
} ReovimUserRuntime;
typedef struct ReovimUserFunctionHost {
 const ReovimValueHost *values;
 const ReovimHashHost *hash;
 hashtab_T *table;
 funccall_T **current, **previous;
 funccal_entry_T **stack;
 int *made_copy;
 bool *want_gc;
 int *backtrace;
 const int *did_emsg;
 bool (*aborted_in_try)(void);
 void (*free_lua)(LuaRef);
 const ReovimEvaluatorHost *evaluator;
 void (*fatal_unref)(void);
 int no_free_count, lua_noref;
 garray_T *funcargs;
 const ReovimGcHost *gc;
 void (*exception_save)(exception_state_T *);
 void (*exception_clear)(void);
 void (*exception_restore)(exception_state_T *);
 int (*lua_callable)(LuaRef,int,typval_T *,typval_T *);
 void (*lua_call)(const char *,size_t,typval_T *,int,typval_T *);
 bool (*undefined)(char *);
 void (*force_abort)(void);
 int *lambda_counter;
 char *lambda_buffer;
 const sctx_T *script_context;
 const char *modified_error;
 const int *debug_tick;
 const int *profiling;
 linenr_T *(*source_line)(void);
 linenr_T (*find_breakpoint)(char *,linenr_T);
 void (*breakpoint)(char *,linenr_T);
 const scid_T *script_id;
 void (*report_pending)(int,void *);
 char *io_buffer;
 size_t io_capacity;
 int defer_command;
 const bool *thrown;
 bool *severe;
 const bool *key_typed;
 bool *wait_return;
 int *message_scroll, *lines_left;
 const int *rows;
 const OptInt *verbose;
 char *(*get_command_line)(int,int,int,bool);
 linenr_T (*sourced_line)(LineGetter,void *);
 void (*block_append)(size_t,const char *);
 void (*last_set)(sctx_T);
 const int *script_count;
 bool **local_usage;
 bool (*profile_definition)(void);
 const ReovimTextHost *text;
 const ReovimUserRuntime *runtime;
 const ReovimUserDefinitionHost *definition;
 ReovimUserCompletionCursor *completion;
 int (*completion_context)(void *);
 int user_completion;
 const ReovimLValueHost *lvalue;
} ReovimUserFunctionHost;
extern const ReovimUserFunctionHost reovim_user_function_host;
extern void reovim_user_func_init(const ReovimUserFunctionHost *host);
extern hashtab_T *reovim_user_func_tbl_get(const ReovimUserFunctionHost *host);
extern ufunc_T *reovim_user_find_func(const ReovimUserFunctionHost *host, const char *name);
extern bool reovim_user_func_is_global(const ReovimUserFunctionHost *host, const ufunc_T *ufunc);
extern bool reovim_user_func_name_refcount(const ReovimUserFunctionHost *host, const char *name);
extern int reovim_user_check_user_func_argcount(const ReovimUserFunctionHost *host, ufunc_T *fp, int argcount);
extern bool reovim_user_func_remove(const ReovimUserFunctionHost *host, ufunc_T *fp);
extern void reovim_user_func_clear_items(const ReovimUserFunctionHost *host, ufunc_T *fp);
extern void reovim_user_func_clear(const ReovimUserFunctionHost *host, ufunc_T *fp, bool force);
extern void reovim_user_func_free(const ReovimUserFunctionHost *host, ufunc_T *fp);
extern void reovim_user_func_clear_free(const ReovimUserFunctionHost *host, ufunc_T *fp, bool force);
extern void reovim_user_func_ptr_unref(const ReovimUserFunctionHost *host, ufunc_T *fp);
extern void reovim_user_func_ptr_ref(const ReovimUserFunctionHost *host, ufunc_T *fp);
extern void reovim_user_func_ref(const ReovimUserFunctionHost *host, char *name);
extern void reovim_user_func_unref(const ReovimUserFunctionHost *host, char *name);
extern void reovim_user_free_funccal(const ReovimUserFunctionHost *host, funccall_T *fc);
extern void reovim_user_free_funccal_contents(const ReovimUserFunctionHost *host, funccall_T *fc);
extern void reovim_user_cleanup_function_call(const ReovimUserFunctionHost *host, funccall_T *fc);
extern void reovim_user_funccal_unref(const ReovimUserFunctionHost *host, funccall_T *fc, ufunc_T *fp, bool force);
extern funccall_T *reovim_user_create_funccal(const ReovimUserFunctionHost *host, ufunc_T *fp, typval_T *rettv);
extern void reovim_user_remove_funccal(const ReovimUserFunctionHost *host);
extern void reovim_user_register_closure(const ReovimUserFunctionHost *host, ufunc_T *fp);
extern void reovim_user_save_funccal(const ReovimUserFunctionHost *host, funccal_entry_T *entry);
extern void reovim_user_restore_funccal(const ReovimUserFunctionHost *host);
extern funccall_T *reovim_user_get_current_funccal(const ReovimUserFunctionHost *host);
extern void reovim_user_set_current_funccal(const ReovimUserFunctionHost *host, funccall_T *fc);
extern bool reovim_user_fc_referenced(const ReovimUserFunctionHost *host, const funccall_T *const fc);
extern bool reovim_user_can_free_funccal(const ReovimUserFunctionHost *host, funccall_T *fc, int copyID);
extern bool reovim_user_free_unref_funccal(const ReovimUserFunctionHost *host, int copyID, int testing);
extern funccall_T *reovim_user_get_funccal(const ReovimUserFunctionHost *host);
extern int reovim_user_func_has_ended(const ReovimUserFunctionHost *host, void *cookie);
extern int reovim_user_func_has_abort(const ReovimUserFunctionHost *host, void *cookie);
extern char *reovim_user_func_name(const ReovimUserFunctionHost *host, void *cookie);
extern linenr_T *reovim_user_func_breakpoint(const ReovimUserFunctionHost *host, void *cookie);
extern int *reovim_user_func_dbg_tick(const ReovimUserFunctionHost *host, void *cookie);
extern int reovim_user_func_level(const ReovimUserFunctionHost *host, void *cookie);
extern int reovim_user_current_func_returned(const ReovimUserFunctionHost *host);
extern int reovim_user_cat_func_name(const ReovimUserFunctionHost *host, char *buf, size_t bufsize, const ufunc_T *fp);
extern ufunc_T *reovim_user_alloc_ufunc(const ReovimUserFunctionHost *host, const char *name, size_t namelen);
extern char *reovim_user_one_function_arg(const ReovimUserFunctionHost *host, char *arg, garray_T *newargs, bool skip);
extern int reovim_user_get_function_args(const ReovimUserFunctionHost *host, char **argp, char endchar, garray_T *newargs, int *varargs,
                             garray_T *default_args, bool skip);
extern dict_T *reovim_user_get_funccal_local_dict(const ReovimUserFunctionHost *host);
extern dict_T *reovim_user_get_funccal_args_dict(const ReovimUserFunctionHost *host);
extern hashtab_T *reovim_user_get_funccal_local_ht(const ReovimUserFunctionHost *host);
extern hashtab_T *reovim_user_get_funccal_args_ht(const ReovimUserFunctionHost *host);
extern dictitem_T *reovim_user_get_funccal_local_var(const ReovimUserFunctionHost *host);
extern dictitem_T *reovim_user_get_funccal_args_var(const ReovimUserFunctionHost *host);
extern dict_T *reovim_user_get_current_funccal_dict(const ReovimUserFunctionHost *host, hashtab_T *ht);
extern void reovim_user_make_partial(const ReovimUserFunctionHost *,dict_T *,typval_T *);
extern hashitem_T *reovim_user_find_hi_in_scoped_ht(const ReovimUserFunctionHost *host, const char *name, hashtab_T **pht);
extern dictitem_T *reovim_user_find_var_in_scoped_ht(const ReovimUserFunctionHost *host, const char *name, const size_t namelen, int no_autoload);
extern bool reovim_user_set_ref_in_previous_funccal(const ReovimUserFunctionHost *host, int copyID);
extern bool reovim_user_set_ref_in_funccal(const ReovimUserFunctionHost *host, funccall_T *fc, int copyID);
extern bool reovim_user_set_ref_in_call_stack(const ReovimUserFunctionHost *host, int copyID);
extern bool reovim_user_set_ref_in_functions(const ReovimUserFunctionHost *host, int copyID);
extern bool reovim_user_set_ref_in_func_args(const ReovimUserFunctionHost *host, int copyID);
extern bool reovim_user_set_ref_in_func(const ReovimUserFunctionHost *host, char *name, ufunc_T *fp_in, int copyID);
extern bool reovim_user_can_add_defer(const ReovimUserFunctionHost *host);
extern void reovim_user_add_defer(const ReovimUserFunctionHost *host, char *name, int argcount_arg, typval_T *argvars);
extern void reovim_user_handle_defer_one(const ReovimUserFunctionHost *host, funccall_T *funccal);
extern void reovim_user_invoke_all_defer(const ReovimUserFunctionHost *host);
extern int reovim_user_call_user_func_check(const ReovimUserFunctionHost *host, ufunc_T *fp, int argcount, typval_T *argvars, typval_T *rettv,
                                funcexe_T *funcexe, dict_T *selfdict);
extern void reovim_user_argv_add_base(const ReovimUserFunctionHost *host, typval_T *const basetv, typval_T **const argvars, int *const argcount,
                          typval_T *const new_argvars, int *const argv_base);
extern int reovim_user_call_func(const ReovimUserFunctionHost *host, const char *funcname, int len, typval_T *rettv, int argcount_in, typval_T *argvars_in,
              funcexe_T *funcexe);
extern int reovim_user_call_simple_luafunc(const ReovimUserFunctionHost *host, const char *funcname, size_t len, typval_T *rettv);
extern int reovim_user_call_simple_func(const ReovimUserFunctionHost *host, const char *funcname, size_t len, typval_T *rettv);
extern char *reovim_user_printable_func_name(const ReovimUserFunctionHost *host, ufunc_T *fp);
extern bool reovim_user_translated_function_exists(const ReovimUserFunctionHost *host, const char *name);
extern bool reovim_user_function_exists(const ReovimUserFunctionHost *host, const char *const name, bool no_deref);
extern String reovim_user_get_lambda_name(const ReovimUserFunctionHost *host);
extern char *reovim_user_register_luafunc(const ReovimUserFunctionHost *host, LuaRef ref);
extern int reovim_user_function_list_modified(const ReovimUserFunctionHost *host, const int prev_ht_changed);
extern char *reovim_user_get_func_line(const ReovimUserFunctionHost *host, int c, void *cookie, int indent, bool do_concat);
extern char *reovim_user_trans_function_name(const ReovimUserFunctionHost *host, char **pp, bool skip, int flags, funcdict_T *fdp, partial_T **partial);
extern bool reovim_user_do_return(const ReovimUserFunctionHost *host, exarg_T *eap, bool reanimate, bool is_cmd, void *rettv);
extern char *reovim_user_get_return_cmd(const ReovimUserFunctionHost *host, void *rettv);
extern varnumber_T reovim_user_callback_call_retnr(const ReovimUserFunctionHost *host, Callback *callback, int argcount, typval_T *argvars);
extern int reovim_user_ex_defer_inner(const ReovimUserFunctionHost *host, char *name, char **arg, const partial_T *const partial,
                          evalarg_T *const evalarg);
extern void reovim_user_free_all_functions(const ReovimUserFunctionHost *host);
extern void reovim_user_emsg_funcname(const ReovimUserFunctionHost *host, const char *errmsg, const char *name);
extern void reovim_user_user_func_error(const ReovimUserFunctionHost *host, int error, const char *name, bool found_var);
extern void reovim_user_ex_return(const ReovimUserFunctionHost *host, exarg_T *eap);
extern void reovim_user_ex_delfunction(const ReovimUserFunctionHost *host, exarg_T *eap);
extern int reovim_user_ex_call_inner(const ReovimUserFunctionHost *host, exarg_T *eap, char *name, char **arg, char *startarg,
                         const funcexe_T *const funcexe_init, evalarg_T *const evalarg);
extern void reovim_user_ex_call(const ReovimUserFunctionHost *host, exarg_T *eap);
extern int reovim_user_get_function_body(const ReovimUserFunctionHost *host, exarg_T *eap, garray_T *newlines, char *line_arg_in,
                             char **line_to_free, bool show_block);
extern int reovim_user_list_func_head(const ReovimUserFunctionHost *host, ufunc_T *fp, bool indent, bool force);
extern void reovim_user_list_functions(const ReovimUserFunctionHost *host, regmatch_T *regmatch);
extern ufunc_T *reovim_user_list_one_function(const ReovimUserFunctionHost *host, exarg_T *eap, char *name, char *p);
extern char *reovim_user_get_scriptlocal_funcname(const ReovimUserFunctionHost *host, char *funcname);
extern int reovim_user_get_lambda_tv(const ReovimUserFunctionHost *host, char **arg, typval_T *rettv, evalarg_T *evalarg);
extern char *reovim_user_save_function_name(const ReovimUserFunctionHost *host, char **name, bool skip, int flags, funcdict_T *fudi);
extern char *reovim_user_list_functions_matching_pat(const ReovimUserFunctionHost *host, exarg_T *eap);
extern void reovim_user_add_nr_var(const ReovimUserFunctionHost *host, dict_T *dp, dictitem_T *v, char *name, varnumber_T nr);
extern void reovim_user_call_user_func(const ReovimUserFunctionHost *host, ufunc_T *fp, int argcount, typval_T *argvars, typval_T *rettv,
                    linenr_T firstline, linenr_T lastline, dict_T *selfdict);
extern void reovim_user_ex_function(const ReovimUserFunctionHost *host, exarg_T *eap);
extern char *reovim_user_get_user_func_name(const ReovimUserFunctionHost *host, expand_T *xp, int idx);
extern void reovim_user_list_func_vars(const ReovimUserFunctionHost *host, int *first);
extern bool reovim_user_eval_fname_sid(const ReovimUserFunctionHost *host, const char *const name);
