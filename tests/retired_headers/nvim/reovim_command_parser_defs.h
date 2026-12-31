#pragma once
#include "nvim/reovim_dispatch_defs.h"
#include "nvim/reovim_normal_command_defs.h"
typedef struct {
 const ReovimDispatchHost *dispatch;
 const ReovimNormalCommandHost *normal;
 const int *ids;
 const uint8_t *skip_flags;
 size_t skip_count;
 bool *pressed_return;
 int *message_skip;
 char *(*ex_getter)(int,void *,int,bool);
 regprog_T *(*compile)(const char *,int);
 fmark_T *(*visual_mark)(buf_T *,int);
 bool (*mark_check)(fmark_T *,const char **);
 size_t mark_line_offset;
 void (*check_cursor)(win_T *);
 void (*save_search)(void);
 void (*restore_search)(void);
 fmark_T *(*mark_get)(buf_T *,win_T *,fmark_T *,MarkGet,int);
 MarkMoveRes (*mark_move)(fmark_T *,MarkMove);
 size_t mark_number_offset,buffer_handle_offset;
 char *(*skip_regexp)(char *,int,int);
 int *search_length;
 int (*search)(oparg_T *,int,int,char *,size_t,int,int,searchit_arg_T *);
 int (*search_at)(win_T *,buf_T *,pos_T *,pos_T *,Direction,char *,size_t,int,int,int,searchit_arg_T *);
 bool (*message)(const char *,int);
 size_t (*quickfix_size)(exarg_T *);

} ReovimParserHost;
extern const ReovimParserHost reovim_command_parser_host;
extern bool reovim_skip_command(const exarg_T *,const ReovimParserHost *);
extern int reovim_parse_modifiers(exarg_T *,const char **,cmdmod_T *,bool,const ReovimParserHost *);
extern int reovim_parse_address(exarg_T *,const char **,bool,const ReovimParserHost *);
extern bool reovim_parse_cmdline(char **,exarg_T *,CmdParseInfo *,const char **,const ReovimParserHost *);
extern int32_t reovim_get_address(exarg_T *,char **,cmd_addr_T,bool,bool,int,int,const char **,const ReovimParserHost *);
extern void reovim_verify_command(const char *,const ReovimParserHost *);
