#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimLValueHost {
 const ReovimEvaluatorHost *evaluator;
 const void *user;
 dict_T *(*vim_dictionary)(void);
 void (*diagnostic)(int,const char *,int);
 bool *severe;
 void (*set_constant)(const char *,size_t,typval_T *,bool,bool);
 void (*invalid_blob)(varnumber_T);
} ReovimLValueHost;
extern const ReovimLValueHost reovim_lvalue_host;
extern int reovim_lvalue_dict_item(const ReovimLValueHost *host, lval_T *lp, char *name, char *key, int len, char **key_end,
                                       typval_T *var1, int flags, bool unlet, typval_T *rettv);
extern int reovim_lvalue_blob(const ReovimLValueHost *host, lval_T *lp, typval_T *var1, typval_T *var2, bool empty1, bool quiet);
extern int reovim_lvalue_list(const ReovimLValueHost *host, lval_T *lp, typval_T *var1, typval_T *var2, bool empty1, int flags,
                         bool quiet);
extern char *reovim_lvalue_subscript(const ReovimLValueHost *host, lval_T *lp, char *p, char *name, typval_T *rettv, hashtab_T *ht,
                                dictitem_T *v, bool unlet, int flags);
extern char *reovim_lvalue_get(const ReovimLValueHost *host, char *const name, typval_T *const rettv, lval_T *const lp, const bool unlet,
               const bool skip, const int flags, const int fne_flags);
extern void reovim_lvalue_clear(const ReovimLValueHost *host, lval_T *lp);
extern void reovim_lvalue_set(const ReovimLValueHost *host, lval_T *lp, char *endp, typval_T *rettv, bool copy, const bool is_const,
                  const char *op);

extern void reovim_f_islocked(const ReovimLValueHost *,typval_T *,typval_T *);
