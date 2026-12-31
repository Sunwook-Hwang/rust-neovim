#pragma once
#include <stdbool.h>
#include <stddef.h>
#include "nvim/ex_eval_defs.h"
#include "nvim/reovim_allocation_defs.h"
#include "nvim/reovim_value_defs.h"
typedef struct {
 except_T **current;
 bool *thrown,*rethrow;
 int *try_level,*errors;
 bool *force_abort,*cause_abort;
 const bool *interrupted;
 const int *silent;
 msglist_T ***messages;
 const ReovimAllocationHost *allocation;
 const ReovimValueHost *values;
 void (*handle_throw)(void);
 const size_t *stack_offsets;
 void (*free_for)(void *);
 const char *(*end_error)(int);
} ReovimExExceptionHost;
extern const ReovimExExceptionHost reovim_ex_exception_host;
extern bool reovim_aborting(const ReovimExExceptionHost *);
extern void reovim_update_force_abort(const ReovimExExceptionHost *);
extern bool reovim_should_abort(int,const ReovimExExceptionHost *);
extern bool reovim_aborted_in_try(const ReovimExExceptionHost *);
extern void reovim_discard_pending_return(typval_T *,const ReovimExExceptionHost *);
extern void reovim_free_msglist(msglist_T *,const ReovimExExceptionHost *);
extern void reovim_free_global_msglist(const ReovimExExceptionHost *);
extern void reovim_exception_state_save(exception_state_T *,const ReovimExExceptionHost *);
extern void reovim_exception_state_restore(const exception_state_T *,const ReovimExExceptionHost *);
extern void reovim_exception_state_clear(const ReovimExExceptionHost *);
extern void reovim_rewind_conditionals(cstack_T *,int,int,int *,const ReovimExExceptionHost *);
extern const char *reovim_get_end_emsg(cstack_T *,const ReovimExExceptionHost *);
extern bool reovim_has_loop_cmd(const char *,const ReovimExExceptionHost *);
