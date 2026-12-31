#pragma once
#include "nvim/reovim_ex_range_defs.h"
#include "nvim/normal_defs.h"
#include "nvim/regexp_defs.h"
#include "nvim/register_defs.h"
typedef struct {
 const ReovimExRangeHost *range;
 const size_t *offsets;
 const int *ids;
 TriState *virtual_op;
 bool *visual_active,*interrupted,*no_reprint;
 optmagic_T *magic;
 void (*mark)(void);
 void (*begin)(int);
 void (*breakcheck)(void);
 void (*end_visual)(void);
 int (*delete)(oparg_T *);
 bool (*yank)(oparg_T *,bool);
 void (*shift)(oparg_T *,bool,int);
 void (*print)(int32_t,bool,bool,bool);
 void (*put)(int,yankreg_T *,int,int,int);
 int (*join)(size_t,bool,bool,bool,bool);
 void (*beep)(void);
 int32_t (*address)(exarg_T *,char **,cmd_addr_T,bool,bool,int,int,const char **);
 int (*move_lines)(int32_t,int32_t,int32_t);
 void (*copy)(int32_t,int32_t,int32_t);
 void (*clear_line)(buf_T *);
 void (*substitute)(exarg_T *);
 int (*preview)(exarg_T *,int,int32_t);
 int (*set_mark)(int);
 void (*undo)(int);
 bool (*forget)(int,bool);
 void (*time)(int,bool,bool,bool);
 void (*hash)(buf_T *,uint8_t *);
 void (*write)(const char *,bool,buf_T *,uint8_t *);
 void (*read_undo)(char *,const uint8_t *,const char *);
 void (*lua)(exarg_T *);
} ReovimExOperationHost;
extern const ReovimExOperationHost reovim_ex_operation_host;
extern void reovim_ex_equal(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_operators(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_print(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_may_print(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_put(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_iput(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_join(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_copymove(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_submagic(exarg_T *,const ReovimExOperationHost *);
extern int reovim_ex_submagic_preview(exarg_T *,int,int32_t,const ReovimExOperationHost *);
extern void reovim_ex_mark(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_undo(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_later(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_wundo(exarg_T *,const ReovimExOperationHost *);
extern void reovim_ex_rundo(exarg_T *,const ReovimExOperationHost *);
