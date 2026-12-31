#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimAllocationHost ReovimAllocationHost;
extern const ReovimAllocationHost reovim_allocation_host;
#include "nvim/context.h"
#include "nvim/memory_defs.h"
typedef Dict ReovimContextDictionary;
typedef struct ReovimContextBuiltinHost {
 const ReovimEvaluatorHost *evaluator;
 const ReovimAllocationHost *allocator;
 const int *all;
 int flags[6],dictionary_kind,no_error;
 int *did_emsg;
} ReovimContextBuiltinHost;
extern const ReovimContextBuiltinHost reovim_context_builtin_host;
extern void reovim_f_ctxget(const ReovimContextBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_ctxpop(const ReovimContextBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_ctxpush(const ReovimContextBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_ctxset(const ReovimContextBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_ctxsize(const ReovimContextBuiltinHost *,typval_T *,typval_T *);
