#pragma once
#include <lauxlib.h>
#include "nvim/reovim_lua_converter_defs.h"
#include "nvim/reovim_expression_defs.h"
#include "nvim/buffer_defs.h"
#include "nvim/regexp_defs.h"
#include "nvim/reovim_mbyte_defs.h"
typedef struct {
 const struct ReovimWindowHost *window_owner;
 const ReovimLuaConverterHost *converter;
 const ReovimExpressionHost *expression;
 dict_T * (*global_dict)(void),*(*vim_dict)(void);
 void * (*find_scope)(int,handle_T,Error *);
 size_t buffer_vars,window_vars,tab_vars;
 void  (*push_error)(lua_State *,const char *,const char *);
 void  (*clear_error)(Error *);
 dictitem_T * (*writable)(dict_T *,String,bool,Error *);
 bool  (*before_vvar)(const char *,dictitem_T *,typval_T *,bool,bool,bool *);
 bool  (*autoload)(const char *,size_t,bool);bool  (*aborting)(void);
 int  (*string_compare)(const char *,const char *);
 bool  (*regexec)(regmatch_T *,const char *,colnr_T);
 void  (*regfree)(regprog_T *);
 regprog_T * (*regcomp)(const char *,Error *);
 buf_T * (*buffer)(handle_T);
 buf_T **current_buffer;
 size_t buffer_file,buffer_lines;
 char * (*line)(buf_T *,linenr_T);
 colnr_T  (*line_length)(buf_T *,linenr_T);
 win_T * (*window)(handle_T);
 void  (*fold)(win_T *,linenr_T,linenr_T);
 const ReovimMbyteHost *mbyte;
 void *command_modifiers; size_t command_size,flags_offset; int *minimum_log_level; int modifier_flags[11];
 void  (*apply_modifiers)(void *);void  (*undo_modifiers)(void *);
 void  (*try_enter)(void *); void  (*try_leave)(void *,Error *);
  bool  (*window_before)(void *,void *,void *); void  (*window_after)(void *);
 void  (*buffer_before)(void *,void *);void  (*buffer_after)(void *);
 lua_CFunction internal_functions[4],public_functions[8]; const luaL_Reg *regex_meta;
 lua_CFunction open_spell,open_base64,open_mpack,open_lpeg,diff,new_json,open_bit;
 bool vendor_bit; void  (*push_vformat)(lua_State *,const char *,void *);
} ReovimLuaStdlibHost;
extern const ReovimLuaStdlibHost reovim_lua_stdlib_host;
extern int reovim_lua_std_utfindex(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_utfpos(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_utfstart(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_utfend(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_byteindex(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_stricmp(lua_State *,const ReovimLuaStdlibHost *);
extern regprog_T ** reovim_lua_std_regex_check(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_regex_match(lua_State *,regprog_T **,char *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_regex_str(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_regex_line(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_regex_gc(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_regex_tostring(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_regex(lua_State *,const ReovimLuaStdlibHost *);
extern dict_T * reovim_lua_std_scope(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_getvar(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_setvar(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_fold(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_iconv(lua_State *,const ReovimLuaStdlibHost *);
extern int reovim_lua_std_with(lua_State *,const ReovimLuaStdlibHost *);
extern void reovim_lua_std_add_internal(lua_State *,const ReovimLuaStdlibHost *);
extern void reovim_lua_std_add_stdlib(lua_State *,bool,const ReovimLuaStdlibHost *);
extern void reovim_lua_std_push_error_va(lua_State *,const char *,void *,const ReovimLuaStdlibHost *);
