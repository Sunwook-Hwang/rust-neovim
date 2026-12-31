#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct {
 const ReovimEvaluatorHost *evaluator;
 int *emsg_skip;
} ReovimIterationHost;
extern const ReovimIterationHost reovim_iteration_host;
extern void *reovim_iteration_eval(const ReovimIterationHost *host, const char *arg, bool *errp, exarg_T *eap, evalarg_T *const evalarg);
extern bool reovim_iteration_next(const ReovimIterationHost *host, void *fi_void, char *arg);
extern void reovim_iteration_free(const ReovimIterationHost *host, void *fi_void);
