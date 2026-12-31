// Legacy-only aliases and remote methods through actual Native ABI.
#include "nvim/api/deprecated.h"
#include "nvim/api/private/helpers.h"
#include "nvim/memory.h"
#include "nvim/lua/executor.h"
#include <lua.h>
Array api_deprecated_fixture(int action,int handle,Integer first,Integer last,bool include_first,bool include_last,String name,Object value,Array args){
 Arena arena=ARENA_EMPTY;Error error=ERROR_INIT;Object result=NIL;int top=lua_gettop(get_global_lstate());
 switch(action){
 case 0:buffer_insert(handle,first,args,&arena,&error);break;
 case 1:result=ARRAY_OBJ(buffer_get_line_slice(handle,first,last,include_first,include_last,&arena,&error));break;
 case 2:buffer_set_line_slice(handle,first,last,include_first,include_last,args,&arena,&error);break;
 case 3:result=buffer_set_var(handle,name,value,&arena,&error);break;
 case 4:result=buffer_del_var(handle,name,&arena,&error);break;
 case 5:result=window_set_var(handle,name,value,&arena,&error);break;
 case 6:result=window_del_var(handle,name,&arena,&error);break;
 case 7:result=tabpage_set_var(handle,name,value,&arena,&error);break;
 case 8:result=tabpage_del_var(handle,name,&arena,&error);break;
 case 9:result=vim_set_var(name,value,&arena,&error);break;
 case 10:result=vim_del_var(name,&arena,&error);break;
 case 11:result=ARRAY_OBJ(nvim_call_atomic(0,args,&arena,&error));break;
 case 12:result=nvim_execute_lua(name,args,&arena,&error);break;
 case 13:nvim_subscribe(0,name);nvim_unsubscribe(0,name);break;
 }
 lua_settop(get_global_lstate(),top);Array out=arena_array(NULL,3);ADD_C(out,INTEGER_OBJ(error.type));ADD_C(out,error.msg?CSTR_TO_OBJ(error.msg):NIL);ADD_C(out,copy_object(result,NULL));api_clear_error(&error);arena_mem_free(arena_finish(&arena));return out;
}
