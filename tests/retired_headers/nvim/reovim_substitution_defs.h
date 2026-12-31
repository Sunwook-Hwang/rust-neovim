#pragma once
#include "nvim/reovim_ex_range_defs.h"
typedef struct {
 const ReovimExRangeHost *range;
 SubReplacementString *replacement;
 char **previous;
 const int *global_default;
 const int *ids;
 char *const *shell,*const *shell_quote,*const *shell_redir;
 bool unix_platform;
 bool (*identifier)(int);
 bool (*rem_backslash)(const char *);
 const char *(*invocation)(const char *,size_t *);
} ReovimSubstitutionHost;
extern const ReovimSubstitutionHost reovim_substitution_host;
extern void reovim_sub_get(SubReplacementString *,const ReovimSubstitutionHost *);
extern void reovim_sub_set(SubReplacementString,const ReovimSubstitutionHost *);
extern void reovim_sub_free(const ReovimSubstitutionHost *);
extern char *reovim_sub_grow(char **,int *,int,const ReovimSubstitutionHost *);
extern char *reovim_sub_flags(char *,void *,int *,const ReovimSubstitutionHost *);
extern int reovim_sub_delimiter(int,const ReovimSubstitutionHost *);
extern char *reovim_sub_skip(char *,int,const ReovimSubstitutionHost *);
extern char *reovim_vimgrep_pattern(char *,char **,int *,const ReovimSubstitutionHost *);
extern char *reovim_filter_pipe(const char *,const ReovimSubstitutionHost *);
extern void reovim_filter_append_redir(char *,size_t,const char *,const char *,const ReovimSubstitutionHost *);
extern void reovim_filter_free_previous(const ReovimSubstitutionHost *);
extern int reovim_filter_has_previous(const ReovimSubstitutionHost *);
extern char *reovim_filter_command(char *,char *,char *,bool,const ReovimSubstitutionHost *);
