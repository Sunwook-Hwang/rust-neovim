#pragma once
#include <lua.h>
#include "nvim/api/private/defs.h"
#include "nvim/memory_defs.h"
#include "nvim/types_defs.h"
#include "nvim/reovim_allocation_defs.h"
#ifndef REOVIM_FWD_DECODE_HOST
#define REOVIM_FWD_DECODE_HOST
typedef struct ReovimDecodeHost ReovimDecodeHost;
extern const ReovimDecodeHost reovim_decode_host;
#endif
#include "nvim/reovim_userfunc_defs.h"
typedef struct {
 size_t maxidx,string_keys_num;
 bool has_string_with_nul;
 ObjectType type;
 lua_Number val;
 bool has_type_key;
} ReovimLuaTableProps;
typedef Dict ReovimLuaDictionary;
typedef struct {
 const ReovimAllocationHost *allocator;
 LuaRef (*empty_dict)(void);
 void (*push_ref)(lua_State *,LuaRef);
 LuaRef (*global_ref)(lua_State *,int);
 void (*stack_error)(int);
 void (*error)(Error *,int,const char *);
 void (*type_error)(Error *,ObjectType,bool);
 int validation,exception,no_error;
 LuaRef (*nil_ref)(void);
 void (*free_ref)(LuaRef);
 void (*free_object)(Object),(*free_array)(Array),(*free_dict)(ReovimLuaDictionary);
 const ReovimDecodeHost *decode;
 const ReovimUserFunctionHost *user;
 int special_null;
 int (*highlight)(const char *,size_t);
 void (*key_error)(Error *,const char *,size_t);
 const ReovimEvaluatorHost *evaluator;
 bool *special;
 void (*container_stack_error)(int);
 void (*internal_error)(const char *);
} ReovimLuaConverterHost;
extern const ReovimLuaConverterHost reovim_lua_converter_host;
extern ReovimLuaTableProps reovim_lua_traverse(lua_State *,const ReovimLuaConverterHost *);
extern void reovim_lua_push_type_index(lua_State *,const ReovimLuaConverterHost *);
extern void reovim_lua_push_value_index(lua_State *,const ReovimLuaConverterHost *);
extern void reovim_lua_push_type(lua_State *,ObjectType,const ReovimLuaConverterHost *);
extern void reovim_lua_create_typed_table(lua_State *,size_t,size_t,ObjectType,const ReovimLuaConverterHost *);
extern void reovim_lua_push_string(lua_State *,String,int,const ReovimLuaConverterHost *);
extern void reovim_lua_push_integer(lua_State *,Integer,int,const ReovimLuaConverterHost *);
extern void reovim_lua_push_boolean(lua_State *,Boolean,int,const ReovimLuaConverterHost *);
extern void reovim_lua_push_float(lua_State *,Float,int,const ReovimLuaConverterHost *);
extern void reovim_lua_push_handle(lua_State *,handle_T,int,const ReovimLuaConverterHost *);
extern ReovimLuaTableProps reovim_lua_check_type(lua_State *,Error *,ObjectType,const ReovimLuaConverterHost *);
extern String reovim_lua_pop_string(lua_State *,Arena *,Error *,const ReovimLuaConverterHost *);
extern Integer reovim_lua_pop_integer(lua_State *,Arena *,Error *,const ReovimLuaConverterHost *);
extern Boolean reovim_lua_pop_boolean(lua_State *,Arena *,Error *,const ReovimLuaConverterHost *);
extern Boolean reovim_lua_pop_boolean_strict(lua_State *,Error *,const ReovimLuaConverterHost *);
extern Float reovim_lua_pop_float(lua_State *,Arena *,Error *,const ReovimLuaConverterHost *);
extern LuaRef reovim_lua_pop_ref(lua_State *,Arena *,Error *,const ReovimLuaConverterHost *);
extern handle_T reovim_lua_pop_handle(lua_State *,Arena *,Error *,const ReovimLuaConverterHost *);
extern void reovim_lua_push_array(lua_State *,Array,int,const ReovimLuaConverterHost *);
extern void reovim_lua_push_dict(lua_State *,ReovimLuaDictionary,int,const ReovimLuaConverterHost *);
extern void reovim_lua_push_object(lua_State *,Object *,int,const ReovimLuaConverterHost *);
extern Array reovim_lua_pop_array_unchecked(lua_State *,ReovimLuaTableProps,Arena *,Error *,const ReovimLuaConverterHost *);
extern Array reovim_lua_pop_array(lua_State *,Arena *,Error *,const ReovimLuaConverterHost *);
extern ReovimLuaDictionary reovim_lua_pop_dict_unchecked(lua_State *,ReovimLuaTableProps,bool,Arena *,Error *,const ReovimLuaConverterHost *);
extern ReovimLuaDictionary reovim_lua_pop_dict(lua_State *,bool,Arena *,Error *,const ReovimLuaConverterHost *);
extern Object reovim_lua_pop_object(lua_State *,bool,Arena *,Error *,const ReovimLuaConverterHost *);
extern void reovim_lua_init_types(lua_State *,const ReovimLuaConverterHost *);
extern bool reovim_lua_pop_value(lua_State *,typval_T *,const ReovimLuaConverterHost *);
extern void reovim_lua_pop_keydict(lua_State *,void *,FieldHashfn,char **,Arena *,Error *,const ReovimLuaConverterHost *);
extern void reovim_lua_push_keydict(lua_State *,void *,KeySetLink *,const ReovimLuaConverterHost *);
extern bool reovim_lua_push_value(lua_State *,typval_T *,int,const ReovimLuaConverterHost *);
