#pragma once
#include "nvim/reovim_autocmd_groups_defs.h"
// Address tokens since Phase 6N: the Rust EngineHost/DispatchHost are `u8`.
typedef unsigned char ReovimAutocmdEngineHost;
typedef unsigned char ReovimAutocmdDispatchHost;
extern const ReovimAutocmdDispatchHost reovim_autocmd_dispatch_host;
bool reovim_autocmd_has_event(event_T event,const ReovimAutocmdDispatchHost *);
bool reovim_autocmd_has_cursorhold(const ReovimAutocmdDispatchHost *);
bool reovim_autocmd_trigger_cursorhold(const ReovimAutocmdDispatchHost *);
bool reovim_autocmd_apply(event_T event, char *fname, char *fname_io, bool force, buf_T *buf,const ReovimAutocmdDispatchHost *);
bool reovim_autocmd_apply_exarg(event_T event, char *fname, char *fname_io, bool force, buf_T *buf,
                          exarg_T *eap,const ReovimAutocmdDispatchHost *);
bool reovim_autocmd_apply_retval(event_T event, char *fname, char *fname_io, bool force, buf_T *buf,
                           int *retval,const ReovimAutocmdDispatchHost *);
void reovim_autocmd_block(const ReovimAutocmdDispatchHost *);
void reovim_autocmd_unblock(const ReovimAutocmdDispatchHost *);
bool reovim_autocmd_is_blocked(const ReovimAutocmdDispatchHost *);
char *reovim_autocmd_disable_event(char *what,const ReovimAutocmdDispatchHost *);
void reovim_autocmd_restore_event(char *old_ei,const ReovimAutocmdDispatchHost *);
int reovim_autocmd_do(char *arg_start, bool do_msg, bool *did_something,const ReovimAutocmdDispatchHost *);
