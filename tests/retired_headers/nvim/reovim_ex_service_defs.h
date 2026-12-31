#pragma once
#include "nvim/reovim_ex_file_defs.h"
typedef struct {
 const ReovimExFileHost *files;
 int *depth;
 const int64_t *maximum_depth;
 void (*start)(void);
 void (*end)(void);
 int (*command)(char *,LineGetter,void *,int);
 int command_flags;
 void (*goto_byte)(int);
 void (*redo)(int);
 void (*float_remove)(bool,int);
 void (*popup)(const char *,int);
 void (*preserve)(buf_T *,bool,bool);
 char *error_buffer;
 size_t error_capacity;
} ReovimExServiceHost;
extern const ReovimExServiceHost reovim_ex_service_host;
extern int reovim_do_cmdline_cmd(const char *,const ReovimExServiceHost *);
extern int reovim_do_cmdline_start(const ReovimExServiceHost *);
extern void reovim_do_cmdline_end(const ReovimExServiceHost *);
extern char *reovim_ex_errmsg(const char *,const char *,const ReovimExServiceHost *);
extern void reovim_ex_goto(exarg_T *,const ReovimExServiceHost *);
extern void reovim_ex_redo(exarg_T *,const ReovimExServiceHost *);
extern void reovim_ex_bang(exarg_T *,const ReovimExServiceHost *);
extern void reovim_ex_fclose(exarg_T *,const ReovimExServiceHost *);
extern void reovim_ex_popup(exarg_T *,const ReovimExServiceHost *);
extern void reovim_ex_preserve(exarg_T *,const ReovimExServiceHost *);
