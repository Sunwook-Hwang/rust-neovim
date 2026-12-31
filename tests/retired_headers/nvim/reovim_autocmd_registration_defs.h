#pragma once
#include "nvim/reovim_autocmd_groups_defs.h"
#include "nvim/runtime_defs.h"
typedef struct {

} ReovimAutocmdRegistrationHost;
extern const ReovimAutocmdRegistrationHost reovim_autocmd_registration_host;
int reovim_autocmd_register(int64_t id, event_T event, const char *pat, int patlen, int group, bool once,
                     bool nested, char *desc, const char *handler_cmd, Callback *handler_fn,const ReovimAutocmdRegistrationHost *);
int reovim_autocmd_event_modify(event_T event, const char *pat, bool once, int nested, const char *cmd,
                     bool del, int group,const ReovimAutocmdRegistrationHost *);
void reovim_autocmd_all_events(const char *pat, bool once, int nested, char *cmd, bool del, int group,const ReovimAutocmdRegistrationHost *);
int reovim_autocmd_delete_event(int group, event_T event, const char *pat,const ReovimAutocmdRegistrationHost *);
void reovim_autocmd_remove_buffer(buf_T *buf,const ReovimAutocmdRegistrationHost *);
