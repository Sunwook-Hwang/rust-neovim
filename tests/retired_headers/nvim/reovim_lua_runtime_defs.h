#pragma once
#include <stdio.h>
#include "nvim/event/defs.h"
#include "nvim/lua/executor.h"
#include "nvim/reovim_lua_converter_defs.h"
#include "nvim/reovim_garray_defs.h"
#include "nvim/message_defs.h"
#include "nvim/reovim_lua_stdlib_defs.h"
typedef struct { char *name; const uint8_t *data; size_t size; } ReovimLuaModule;
typedef unsigned char ReovimLuaRuntimeHost;  // address token (batch 24 z1)
extern const ReovimLuaRuntimeHost reovim_lua_runtime_host;
extern lua_State * reovim_lua_get_global(const ReovimLuaRuntimeHost *);
extern const char * reovim_lua_get_error(lua_State *,size_t *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_error(lua_State *,const char *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_pcall(lua_State *,int,int,const ReovimLuaRuntimeHost *);
extern int reovim_lua_fast_call(lua_State *,int,int,int,const ReovimLuaRuntimeHost *);
extern int reovim_lua_thread_common_call(lua_State *,int,int,int,bool,const ReovimLuaRuntimeHost *);
extern int reovim_lua_thread_call(lua_State *,int,int,int,const ReovimLuaRuntimeHost *);
extern int reovim_lua_thread_callback_call(lua_State *,int,int,int,const ReovimLuaRuntimeHost *);
extern int reovim_lua_thread_c_call(lua_State *,lua_CFunction,void *,int,const ReovimLuaRuntimeHost *);
extern LuaRef reovim_lua_ref(lua_State *,nlua_ref_state_t *,int,const ReovimLuaRuntimeHost *);
extern LuaRef reovim_lua_ref_global(lua_State *,int,const ReovimLuaRuntimeHost *);
extern void reovim_lua_unref(lua_State *,nlua_ref_state_t *,LuaRef,const ReovimLuaRuntimeHost *);
extern void reovim_lua_unref_global(lua_State *,LuaRef,const ReovimLuaRuntimeHost *);
extern void reovim_lua_free_ref(LuaRef,const ReovimLuaRuntimeHost *);
extern void reovim_lua_push_ref(lua_State *,LuaRef,const ReovimLuaRuntimeHost *);
extern LuaRef reovim_lua_copy_ref(LuaRef,const ReovimLuaRuntimeHost *);
extern nlua_ref_state_t * reovim_lua_new_ref_state(lua_State *,bool,const ReovimLuaRuntimeHost *);
extern nlua_ref_state_t * reovim_lua_get_ref_state(lua_State *,const ReovimLuaRuntimeHost *);
extern LuaRef reovim_lua_get_nil_ref(lua_State *,const ReovimLuaRuntimeHost *);
extern LuaRef reovim_lua_get_empty_dict_ref(lua_State *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_ref_count(const ReovimLuaRuntimeHost *);
extern int reovim_lua_init_argv(lua_State *,char **,int,int,const ReovimLuaRuntimeHost *);
extern int reovim_lua_in_fast_event(lua_State *,const ReovimLuaRuntimeHost *);
extern bool reovim_lua_deferred_safe(const ReovimLuaRuntimeHost *);
extern int reovim_lua_is_thread(lua_State *,const ReovimLuaRuntimeHost *);
extern bool reovim_lua_is_table(const typval_T *,const ReovimLuaRuntimeHost *);
extern char * reovim_lua_table_callable(const typval_T *,const ReovimLuaRuntimeHost *);
extern bool reovim_lua_ref_is_function(LuaRef,const ReovimLuaRuntimeHost *);
extern int reovim_lua_nil_tostring(lua_State *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_nil_index(lua_State *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_empty_dict_tostring(lua_State *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_typval_exec(const char *,size_t,const char *,typval_T *,int,bool,typval_T *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_typval_eval(String,typval_T *,typval_T *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_typval_call(const char *,size_t,typval_T *,int,typval_T *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_typval_callable(LuaRef,int,typval_T *,typval_T *,const ReovimLuaRuntimeHost *);
extern Object reovim_lua_pop_retval(lua_State *,int,Arena *,int,Error *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_mode_ret(int,const ReovimLuaRuntimeHost *);
extern Object reovim_lua_exec(String,const char *,Array,int,Arena *,Error *,const ReovimLuaRuntimeHost *);
extern Object reovim_lua_call_ref_ctx(bool,LuaRef,const char *,Array,int,Arena *,Error *,const ReovimLuaRuntimeHost *);
extern Object reovim_lua_call_ref(LuaRef,const char *,Array,int,Arena *,Error *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_schedule(lua_State *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_schedule_event(void **,const ReovimLuaRuntimeHost *);
extern int reovim_lua_module_preloader(lua_State *,const ReovimLuaRuntimeHost *);
extern bool reovim_lua_init_packages(lua_State *,bool,const ReovimLuaRuntimeHost *);
extern int reovim_lua_getenv(lua_State *,const ReovimLuaRuntimeHost *);
extern bool reovim_lua_wait_condition(lua_State *,int *,bool *,int *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_wait(lua_State *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_timer_close(void *,void *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_timer_due(void *,void *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_print(lua_State *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_print_event(void **,const ReovimLuaRuntimeHost *);
extern int reovim_lua_require(lua_State *,const ReovimLuaRuntimeHost *);
extern bool reovim_lua_exec_file(const char *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_exec_ga(garray_T *,char *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_ex_lua(exarg_T *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_ex_luafile(exarg_T *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_user_expand(void *,typval_T *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_expand_pat(void *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_expand_get_matches(int *,char ***,const ReovimLuaRuntimeHost *);
extern int reovim_lua_rpc(lua_State *,bool,const ReovimLuaRuntimeHost *);
extern int reovim_lua_rpcnotify(lua_State *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_rpcrequest(lua_State *,const ReovimLuaRuntimeHost *);
extern bool reovim_lua_execute_on_key(int,char *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_init_defaults(const ReovimLuaRuntimeHost *);
extern bool reovim_lua_viml_fast(const char *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_call(lua_State *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_common_vim_init(lua_State *,bool,bool,const ReovimLuaRuntimeHost *);
extern bool reovim_lua_state_init(lua_State *,const ReovimLuaRuntimeHost *);
extern lua_State * reovim_lua_init_state(bool,const ReovimLuaRuntimeHost *);
extern lua_State * reovim_lua_thread_acquire_vm(const ReovimLuaRuntimeHost *);
extern void reovim_lua_common_free_all_mem(lua_State *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_free_all_mem(const ReovimLuaRuntimeHost *);
extern void reovim_lua_init(char **,int,int,const ReovimLuaRuntimeHost *);
extern void reovim_lua_set_sctx(sctx_T *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_ui_attach(lua_State *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_ui_detach(lua_State *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_thread_runtime(lua_State *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_luv_error_event(void **,const ReovimLuaRuntimeHost *);
extern void reovim_lua_run_script(char **,int,int,const ReovimLuaRuntimeHost *);
extern bool reovim_lua_func_exists(const char *,const ReovimLuaRuntimeHost *);
extern char *reovim_lua_funcref_str(LuaRef,Arena *,const ReovimLuaRuntimeHost *);
extern void reovim_lua_ex_luado(exarg_T *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_debug(lua_State *,const ReovimLuaRuntimeHost *);
extern int reovim_lua_do_ucmd(void *,exarg_T *,bool,const ReovimLuaRuntimeHost *);
