#pragma once
#include "nvim/reovim_value_defs.h"
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/reovim_userfunc_defs.h"
typedef int (*ReovimSortCompare)(const void *,const void *,const void *);
typedef struct ReovimValueControlHost { const ReovimValueHost *values; int *depth; int max_depth; const char *nested_error; const char *invalid_argument; const ReovimEvaluatorHost *evaluator; const ReovimUserFunctionHost *user; void **sort_info; int compare_fail; void (*sort_array)(void *,size_t,size_t,const void *,ReovimSortCompare); const char *list_error; const char *empty_string; char *unchecked_buffer,*checked_buffer; } ReovimValueControlHost;
extern const ReovimValueControlHost reovim_value_control_host;
extern void reovim_value_item_lock(const ReovimValueControlHost *,typval_T *,int,bool,bool);
extern int reovim_value_parse_sort(const ReovimValueControlHost *,typval_T *,void *);
extern int reovim_value_compare(const ReovimValueControlHost *,const void *,const void *,bool);
extern int reovim_value_compare_function(const ReovimValueControlHost *,const void *,const void *,bool);
extern void reovim_value_do_sort(const ReovimValueControlHost *,list_T *,void *);
extern void reovim_value_do_uniq(const ReovimValueControlHost *,list_T *,void *);
extern void reovim_value_sort_uniq(const ReovimValueControlHost *,typval_T *,typval_T *,bool);
extern int reovim_value_clear_func_start(const ReovimValueControlHost *,typval_T *,char *);
extern void reovim_value_clear_func_end(const ReovimValueControlHost *,typval_T *,int);
extern int reovim_value_clear_list_start(typval_T *,void *);
extern int reovim_value_clear_dict_start(typval_T *,dict_T **,const void *,void *);
extern void reovim_value_clear_list_end(const ReovimValueControlHost *,typval_T *);
extern void reovim_value_clear_dict_end(const ReovimValueControlHost *,typval_T *,dict_T **,const void *);
extern void reovim_value_clear_empty_dict(const ReovimValueControlHost *,typval_T *,dict_T **);
extern void reovim_value_keys(const ReovimValueControlHost *,typval_T *,typval_T *);
extern void reovim_value_values(const ReovimValueControlHost *,typval_T *,typval_T *);
extern void reovim_value_dict_items(const ReovimValueControlHost *,typval_T *,typval_T *);
extern void reovim_value_sort(const ReovimValueControlHost *,typval_T *,typval_T *);
extern void reovim_value_uniq(const ReovimValueControlHost *,typval_T *,typval_T *);
extern int reovim_value_compare_keep(const ReovimValueControlHost *,const void *,const void *);
extern int reovim_value_compare_stable(const ReovimValueControlHost *,const void *,const void *);
extern int reovim_value_compare_function_keep(const ReovimValueControlHost *,const void *,const void *);
extern int reovim_value_compare_function_stable(const ReovimValueControlHost *,const void *,const void *);
extern int reovim_value_check_buffer(const ReovimValueControlHost *,const typval_T *,int);
extern int reovim_value_check_lnum(const ReovimValueControlHost *,const typval_T *,int);
extern int reovim_value_check_optional_dict(const ReovimValueControlHost *,const typval_T *,int);
extern int reovim_value_check_optional_number(const ReovimValueControlHost *,const typval_T *,int);
extern int reovim_value_check_optional_string(const ReovimValueControlHost *,const typval_T *,int);
extern int reovim_value_check_optional_string_list(const ReovimValueControlHost *,const typval_T *,int);
extern int reovim_value_dict_add_str(const ReovimValueControlHost *,dict_T *,const char *,size_t,const char *);
extern int64_t reovim_value_dict_number(const ReovimValueControlHost *,const dict_T *,const char *);
extern bool reovim_value_dict_has_key(const ReovimValueControlHost *,const dict_T *,const char *);
extern dictitem_T * reovim_value_dict_item_alloc(const ReovimValueControlHost *,const char *);
extern int reovim_value_dict_wrong_name(const ReovimValueControlHost *,dict_T *,typval_T *,const char *);
extern int64_t reovim_value_bool(const ReovimValueControlHost *,const typval_T *);
extern int64_t reovim_value_bool_checked(const ReovimValueControlHost *,const typval_T *,bool *);
extern int64_t reovim_value_number(const ReovimValueControlHost *,const typval_T *);
extern const char * reovim_value_get_string(const ReovimValueControlHost *,const typval_T *);
extern const char * reovim_value_string_checked(const ReovimValueControlHost *,const typval_T *);
extern const char * reovim_value_string_buffer(const ReovimValueControlHost *,const typval_T *,char *);
extern listitem_T * reovim_value_list_item_alloc(const ReovimValueControlHost *);

extern int reovim_value_clear_full(const ReovimValueControlHost *,typval_T *);
