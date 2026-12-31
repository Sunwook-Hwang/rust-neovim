#pragma once
#include "nvim/reovim_autocmd_registration_defs.h"
#include "nvim/reovim_allocation_defs.h"
#include "nvim/cmdexpand_defs.h"
#include "nvim/event/loop.h"
typedef struct {

} ReovimAutocmdCommandHost;
extern const ReovimAutocmdCommandHost reovim_autocmd_command_host;
void reovim_autocmd_group_command(char *arg, bool del_group,const ReovimAutocmdCommandHost *);
void reovim_autocmd_show_all(int group, const char *pat,const ReovimAutocmdCommandHost *);
void reovim_autocmd_show_event(int group, event_T event, const char *pat,const ReovimAutocmdCommandHost *);
void reovim_autocmd_command(exarg_T *eap, char *arg_in, int forceit,const ReovimAutocmdCommandHost *);
char *reovim_autocmd_context(expand_T *xp, char *arg, bool doautocmd,const ReovimAutocmdCommandHost *);
void reovim_autocmd_queue_init(const ReovimAutocmdCommandHost *);
void reovim_autocmd_queue_free(const ReovimAutocmdCommandHost *);
