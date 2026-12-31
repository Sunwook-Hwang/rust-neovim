#pragma once
#include "nvim/reovim_ex_range_defs.h"
#include "nvim/reovim_substitution_defs.h"
#include "nvim/reovim_value_defs.h"
#include "nvim/cmdexpand_defs.h"
#include "nvim/regexp_defs.h"
#include "nvim/autocmd_defs.h"
#include "nvim/option_defs.h"
typedef struct {
 const ReovimExRangeHost *range;
 const ReovimSubstitutionHost *substitution;
 const ReovimValueHost *values;
 const size_t *offsets;
 const int *ids;
 char *dollar_command,*io;
 size_t io_size;
 char *name;
 size_t path_size;
 bool unix_platform;
 char *const *escape_chars;
 char *const *cpoptions;
 const int *wildcard_ignore_case;
 char *const *grep_program,*const *make_program;
 sctx_T *context;
 int *textlock;
 char *const *find_option;
 Callback *find_callback;
 char *const *autocmd_name;
 bool *autocmd_full;
 const int *autocmd_buffer;
 char *const *autocmd_match;
 void (*complete)(const char *,expand_T *,regmatch_T *,char ***,int *,CompleteListItemGetter,bool);
 const CompleteListItemGetter *complete_getters;
 int (*head_offset)(const char *,const char *);
 void (*copy_character)(const char **,char **);
 int (*grep_internal)(cmdidx_T);
 void (*make_message)(const char *);
 bool (*error)(const char *);
 size_t (*identifier)(char **,int,int *);
 char *(*cursor_filename)(int,int,int32_t *);
 char *(*all_arguments)(void);
 list_T *(*oldfiles)(void);
 buf_T *(*find_buffer)(int);
 char *(*shorten)(char *);
 char *(*stack_file)(int);
 const char *(*sourcing_name)(void);
 int32_t (*sourcing_line)(void);
 int (*modify)(char *,bool,size_t *,char **,char **,size_t *);
 bool (*wildcard)(const char *);
 int (*skip_expression)(char **,evalarg_T *);
 char *(*expand_environment)(char *);
 size_t (*expand_environment_escape)(const char *,char *,int,bool,bool,char *);
 char *(*escaped)(const char *,const char *);
 void (*halve_backslashes)(char *);
 char *(*expand_one)(char *,int,int,int);
 void (*trailing_spaces)(char *);
 sctx_T *(*option_context)(OptIndex);
 bool (*callback_call)(Callback *,int,typval_T *,typval_T *);
 void (*clear_value)(typval_T *);
 int (*copy_id)(void);
 int (*set_callback)(char *,Callback *);
 void (*free_callback)(Callback *);
 char *(*local_function_name)(char *);
 bool (*reference)(Callback *,int,ht_stack_T **,list_stack_T **);
} ReovimFilenameHost;
extern const ReovimFilenameHost reovim_filename_host;
extern ssize_t reovim_cmdline_variable(const char *,size_t *);
extern int reovim_expand_argopt(char *,expand_T *,regmatch_T *,char ***,int *,const ReovimFilenameHost *);
extern void reovim_append_command(const char *,const ReovimFilenameHost *);
extern char *reovim_replace_cmdline(exarg_T *,char *,size_t,char *,char **,const ReovimFilenameHost *);
extern char *reovim_replace_makeprg(exarg_T *,char *,char **,const ReovimFilenameHost *);
extern char *reovim_eval_filename(char *,const char *,size_t *,int32_t *,const char **,int *,bool,const ReovimFilenameHost *);
extern char *reovim_expand_sfile(char *,const ReovimFilenameHost *);
extern char *reovim_skip_grep_pattern(exarg_T *,const ReovimFilenameHost *);
extern void reovim_separate_nextcmd(exarg_T *,const ReovimFilenameHost *);
extern int reovim_expand_filename(exarg_T *,char **,const char **,const ReovimFilenameHost *);
extern Callback *reovim_find_callback(const ReovimFilenameHost *);
extern list_T *reovim_call_findfunc(char *,BoolVarValue,const ReovimFilenameHost *);
extern int reovim_expand_findfunc(char *,char ***,int *,const ReovimFilenameHost *);
extern char *reovim_findfunc_file(char *,size_t,int,const ReovimFilenameHost *);
extern const char *reovim_set_findfunc(optset_T *,const ReovimFilenameHost *);
extern void reovim_free_findfunc(const ReovimFilenameHost *);
extern bool reovim_ref_findfunc(int,const ReovimFilenameHost *);
