#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimGcRootHost {
 garray_T *stack;
 bool *want,*may,*at_exit;
 int (*copy_id)(void);
 int (*script_count)(void);
 hashtab_T *(*script_table)(int);
 hashtab_T *(*globals)(void),*(*vimvars)(void);
 void **buffers,**tabs,**current_tab,**windows;
 size_t buffer_offsets[11],tab_offsets[3],window_offsets[2];
 int (*autocmd_count)(void);
 void *(*autocmd_window)(int);
 bool (*special[5])(int);
 bool (*completions)(Callback *,int,int);
 const void *(*registers)(const void *),*(*marks)(const void *);
 void *channels,*timers;
 size_t channel_offsets[3],timer_offset;
 const OptInt *verbose;
 void (*aborted_message)(void);
} ReovimGcRootHost;
extern const ReovimGcRootHost reovim_gc_root_host;
extern int reovim_gc_script_count(void);
extern hashtab_T *reovim_gc_script_table(int);
extern hashtab_T *reovim_gc_global_table(void);
extern hashtab_T *reovim_gc_vim_table(void);
typedef struct ReovimGcHost {
 const ReovimEvaluatorHost *evaluator;
 const void *user;
 void (*fatal)(void);
 const ReovimGcRootHost *root;
} ReovimGcHost;
extern const ReovimGcHost reovim_gc_host;
extern bool reovim_gc_hash(const ReovimGcHost *host, hashtab_T *ht, int copyID, list_stack_T **list_stack);
extern bool reovim_gc_list(const ReovimGcHost *host, list_T *l, int copyID, ht_stack_T **ht_stack);
extern bool reovim_gc_dict(const ReovimGcHost *host, dict_T *dd, int copyID, ht_stack_T **ht_stack,
                                 list_stack_T **list_stack);
extern bool reovim_gc_item_list(const ReovimGcHost *host, list_T *ll, int copyID, ht_stack_T **ht_stack,
                                 list_stack_T **list_stack);
extern bool reovim_gc_partial(const ReovimGcHost *host, partial_T *pt, int copyID, ht_stack_T **ht_stack,
                                    list_stack_T **list_stack);
extern bool reovim_gc_item(const ReovimGcHost *host, typval_T *tv, int copyID, ht_stack_T **ht_stack, list_stack_T **list_stack);
extern int reovim_gc_free_unref(const ReovimGcHost *host, int copyID);
extern bool reovim_gc_collect(const ReovimGcHost *host, bool testing);
extern int reovim_gc_globals(const ReovimGcHost *host, int copyID);
extern bool reovim_gc_vimvars(const ReovimGcHost *host, int copyID);
extern bool reovim_gc_scripts(const ReovimGcHost *host, int copyID);
extern void reovim_f_garbagecollect(const ReovimGcHost *,typval_T *argvars, typval_T *rettv);
