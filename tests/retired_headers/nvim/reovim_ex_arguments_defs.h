#pragma once
#include "nvim/ex_cmds_defs.h"
#include "nvim/cmdexpand_defs.h"
#include "nvim/reovim_allocation_defs.h"
typedef struct {
 const size_t *offsets;
 const int *ids;
 const ReovimAllocationHost *allocation;
 bool (*valid_register)(int,bool);
 void (*set_expression)(char *);
 char *dollar;
 const uint8_t *byte_lengths;
} ReovimExArgumentHost;
extern const ReovimExArgumentHost reovim_ex_argument_host;
extern char *reovim_cmd_find_nextcmd(const char *);
extern char *reovim_cmd_check_nextcmd(char *);
extern bool reovim_cmd_checkforcmd(char **,const char *,int);
extern int reovim_cmd_one_letter(const char *,int *,const ReovimExArgumentHost *);
extern bool reovim_cmd_has_expr_args(int,const ReovimExArgumentHost *);
extern char *reovim_cmd_skip_arg(char *,bool,const ReovimExArgumentHost *);
extern char *reovim_cmd_getargcmd(char **,const ReovimExArgumentHost *);
extern void reovim_cmd_get_flags(exarg_T *,const ReovimExArgumentHost *);
extern bool reovim_cmd_parse_bang(const exarg_T *,char **,const ReovimExArgumentHost *);
extern void reovim_cmd_parse_register(exarg_T *,const ReovimExArgumentHost *);
extern int reovim_cmd_get_bad_opt(const char *,exarg_T *,const ReovimExArgumentHost *);
extern char *reovim_cmd_get_bad_name(expand_T *,int);
extern char *reovim_cmd_get_argopt_name(expand_T *,int);
extern int reovim_cmd_getargopt(exarg_T *,const ReovimExArgumentHost *);
