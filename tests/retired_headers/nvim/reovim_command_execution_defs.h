#pragma once
#include "nvim/reovim_command_parser_defs.h"
typedef struct {
 const ReovimParserHost *parser;
 const int *ids;
 int *nesting;
 bool *syntax_error;
 const bool *exiting;
 size_t terminal_offset;
 LineGetter autocmd_getter;
 void (*breakpoint)(exarg_T *);
 int (*ask)(void);
 int (*function_returned)(void);
 void (*finish)(exarg_T *,bool);
 bool (*return_value)(exarg_T *,bool,bool,void *);
} ReovimCommandExecutionHost;
extern const ReovimCommandExecutionHost reovim_command_execution_host;
extern char *reovim_do_one_cmd(char **,int,cstack_T *,LineGetter,void *,const ReovimCommandExecutionHost *);
