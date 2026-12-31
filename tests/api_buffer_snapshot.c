// Non-Lua and legacy contracts through actual Native API headers.
#include <assert.h>
#include <string.h>
#include "nvim/api/buffer.h"
#include "nvim/api/deprecated.h"
#include "nvim/api/private/helpers.h"
#include "nvim/api/private/dispatch.h"
#include "nvim/channel.h"
#include "nvim/msgpack_rpc/channel.h"
#include "nvim/memory.h"
Array api_buffer_fixture_lines(Buffer b,Integer start,Integer end,bool vim_channel) {
 Arena arena=ARENA_EMPTY;Error error=ERROR_INIT;
 Array result=nvim_buf_get_lines(vim_channel?VIML_INTERNAL_CALL:0,b,start,end,true,&arena,NULL,&error);
 Array out=arena_array(NULL,3);
 ADD_C(out,INTEGER_OBJ(error.type));ADD_C(out,error.msg?CSTR_TO_OBJ(error.msg):NIL);
 ADD_C(out,ARRAY_OBJ(copy_array(result,NULL)));
 api_clear_error(&error);arena_mem_free(arena_finish(&arena));return out;
}
Array api_buffer_fixture_legacy(Buffer b,Integer index,int action,const char *data,size_t size) {
 Arena arena=ARENA_EMPTY;Error error=ERROR_INIT;String result=STRING_INIT;
 if(action==0)result=buffer_get_line(b,index,&arena,&error);
 if(action==1)buffer_set_line(b,index,(String){.data=(char *)data,.size=size},&arena,&error);
 if(action==2)buffer_del_line(b,index,&arena,&error);
 Array out=arena_array(NULL,3);ADD_C(out,INTEGER_OBJ(error.type));ADD_C(out,error.msg?CSTR_TO_OBJ(error.msg):NIL);ADD_C(out,STRING_OBJ(copy_string(result,NULL)));
 api_clear_error(&error);arena_mem_free(arena_finish(&arena));return out;
}
Array api_buffer_fixture_remote(Buffer b) {
 Error error=ERROR_INIT;Channel *channel=channel_alloc(kChannelStreamInternal);rpc_start(channel);
 Dict(buf_attach) opts={0};Array out=arena_array(NULL,6);
 ADD_C(out,BOOLEAN_OBJ(nvim_buf_attach(channel->id,b,false,&opts,&error)));assert(!ERROR_SET(&error));
 ADD_C(out,BOOLEAN_OBJ(nvim_buf_attach(channel->id,b,true,&opts,&error)));assert(!ERROR_SET(&error));
 ADD_C(out,BOOLEAN_OBJ(nvim_buf_detach(channel->id,b,&error)));assert(!ERROR_SET(&error));
 ADD_C(out,BOOLEAN_OBJ(nvim_buf_detach(channel->id,b,&error)));assert(!ERROR_SET(&error));
 ADD_C(out,BOOLEAN_OBJ(nvim_buf_detach(channel->id,-1,&error)));
 ADD_C(out,INTEGER_OBJ(error.type));api_clear_error(&error);
 assert(channel_close(channel->id,kChannelPartAll,NULL));return out;
}
