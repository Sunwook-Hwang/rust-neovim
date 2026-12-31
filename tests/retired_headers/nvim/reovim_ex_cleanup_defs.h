#pragma once
#include "nvim/reovim_ex_pending_defs.h"
typedef struct {const ReovimExPendingHost *pending;uint8_t policy_checks;} ReovimExCleanupHost;
extern const ReovimExCleanupHost reovim_ex_cleanup_host;
extern int reovim_cleanup_conditionals(cstack_T *,int,int,const ReovimExCleanupHost *);
extern void reovim_enter_cleanup(cleanup_T *,const ReovimExCleanupHost *);
extern void reovim_leave_cleanup(cleanup_T *,const ReovimExCleanupHost *);
extern void reovim_do_throw(cstack_T *,const ReovimExCleanupHost *);
