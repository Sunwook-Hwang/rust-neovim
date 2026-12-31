#pragma once
#include "nvim/ex_cmds_defs.h"
#include "nvim/garray_defs.h"
#include "nvim/reovim_garray_defs.h"
#include "nvim/reovim_allocation_defs.h"
#include "nvim/reovim_command_boundary_defs.h"
typedef struct {
 const ReovimArrayHost *array;
 const ReovimAllocationHost *allocation;
 const ReovimCommandBoundaryHost *command;
 garray_T *stack;
 size_t stack_entry_size,stack_line_offset;
 bool *key_typed;
 LineGetter loop_getter;
} ReovimExLineHost;
extern const ReovimExLineHost reovim_ex_line_host;
extern bool reovim_cmd_getline_equal(LineGetter,void *,LineGetter,const ReovimExLineHost *);
extern void *reovim_cmd_getline_cookie(LineGetter,void *,const ReovimExLineHost *);
extern char *reovim_cmd_loop_line(int,void *,int,bool,const ReovimExLineHost *);
extern void reovim_cmd_store_line(garray_T *,const char *,const ReovimExLineHost *);
