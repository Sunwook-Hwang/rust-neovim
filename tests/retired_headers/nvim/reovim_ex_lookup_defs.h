#pragma once
#include "nvim/reovim_ex_arguments_defs.h"
#include "nvim/usercmd.h"
#ifndef REOVIM_FWD_USER_COMMAND_HOSTS
#define REOVIM_FWD_USER_COMMAND_HOSTS
typedef struct ReovimRegistryHost ReovimRegistryHost;
typedef struct ReovimUserContextHost ReovimUserContextHost;
extern const ReovimRegistryHost reovim_registry_host;
extern const ReovimUserContextHost reovim_user_context_host;
#endif
typedef struct {const char *name;int minimum,count;} ReovimCommandModifier;
typedef struct {
 const ReovimExArgumentHost *arguments;
 const CommandDefinition *commands;
 int count,generated_count;
 const uint16_t *index1;
 const uint8_t *index2;
 const ReovimCommandModifier *modifiers;
 size_t modifier_count;
 const int *ids;
 const ex_func_T *functions;
 const ReovimUserContextHost *users;
 const ReovimRegistryHost *registry;
 void (*fatal)(void);
 const char *(*get_string)(const typval_T *);
 size_t user_index;
 int expand_nothing;
} ReovimExLookupHost;
extern const ReovimExLookupHost reovim_ex_lookup_host;
extern char *reovim_cmd_find_ex_command(exarg_T *,int *,const ReovimExLookupHost *);
extern int reovim_cmd_exists(const char *,exarg_T *,const ReovimExLookupHost *);
extern int reovim_cmd_get_cmdidx(const char *,size_t,const ReovimExLookupHost *);
extern uint32_t reovim_cmd_get_argt(int,const ReovimExLookupHost *);
extern bool reovim_cmd_is_loclist(int,const ReovimExLookupHost *);
extern bool reovim_cmd_is_map(int,const ReovimExLookupHost *);
extern bool reovim_cmd_is_ni(int,const ReovimExLookupHost *);
extern char *reovim_cmd_after_range(exarg_T *,const ReovimExLookupHost *);
extern void reovim_cmd_fullcommand(typval_T *,typval_T *,exarg_T *,const ReovimExLookupHost *);
extern char *reovim_cmd_get_name(expand_T *,int,const ReovimExLookupHost *);
