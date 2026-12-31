// Remote-only API contracts through actual Native headers; no UI attachment.
#include <assert.h>
#include <string.h>
#include "nvim/api/vim.h"
#include "nvim/api/private/helpers.h"
#include "nvim/memory.h"
#include "nvim/globals.h"
#include "nvim/channel.h"
#include "nvim/msgpack_rpc/channel.h"
#include "nvim/terminal.h"
#include "nvim/lua/executor.h"
typedef struct { ArrayBuilder rv;Arena *arena; } RuntimeCookie;
/* NATIVE_CALLBACKS */
static Object field(Dict d,const char *key) {
  for(size_t i=0;i<d.size;i++) if(!strcmp(d.items[i].key.data,key)) return d.items[i].value;
  return NIL;
}
Array api_vim_fixture_metadata(uint64_t id) {
  Arena arena=ARENA_EMPTY;
  Array info=nvim_get_api_info(id,&arena);
  assert(info.size==2 && info.items[1].type==kObjectTypeDict);
  Dict metadata=info.items[1].data.dict;
  Object version=field(metadata,"version"),functions=field(metadata,"functions");
  assert(version.type==kObjectTypeDict && functions.type==kObjectTypeArray);
  Array out=arena_array(NULL,3);
  ADD_C(out,INTEGER_OBJ(info.items[0].data.integer));
  ADD_C(out,INTEGER_OBJ(field(version.data.dict,"major").data.integer));
  ADD_C(out,INTEGER_OBJ((Integer)functions.data.array.size));
  arena_mem_free(arena_finish(&arena));return out;
}
Array api_vim_fixture_remote(uint64_t id,bool major) {
  Arena arena=ARENA_EMPTY;Error error=ERROR_INIT;
  Dict version=arena_dict(&arena,1);
  if(major) PUT_C(version,"major",INTEGER_OBJ(9));
  Channel *channel=channel_alloc(kChannelStreamInternal);rpc_start(channel);
  nvim_set_client_info(channel->id,cstr_as_string("fixture"),version,cstr_as_string("remote"),(Dict)ARRAY_DICT_INIT,(Dict)ARRAY_DICT_INIT,&arena,&error);
  assert(!ERROR_SET(&error));
  nvim__chan_set_detach(id==0?channel->id:id,false,&error);
  Array out=arena_array(NULL,5);
  ADD_C(out,INTEGER_OBJ(error.type));
  ADD_C(out,error.msg?CSTR_TO_OBJ(error.msg):NIL);
  ADD_C(out,INTEGER_OBJ((Integer)version.size));
  Object stored=field(channel->rpc.info,"version");
  assert(stored.type==kObjectTypeDict);
  ADD_C(out,field(stored.data.dict,"major"));
  ADD_C(out,BOOLEAN_OBJ(channel->detach));
  assert(channel_close(channel->id,kChannelPartAll,NULL));
  api_clear_error(&error);arena_mem_free(arena_finish(&arena));return out;
}

void api_vim_fixture_write(uint64_t id,const char *text,size_t size) {
  Channel *channel=find_channel(id);assert(channel);
#ifdef REOVIM_RUST_CORE
  reovim_api_vim_term_write_native(text,size,channel);
#else
  term_write(text,size,channel);
#endif
}
Array api_vim_fixture_runtime(bool all) {
  Arena arena=ARENA_EMPTY;RuntimeCookie cookie={.arena=&arena};kvi_init(cookie.rv);
  char *names[]={"first","한🙂","third"};
#ifdef REOVIM_RUST_CORE
  extern bool reovim_api_vim_find_runtime_cb(const ReovimApiVimHost *,int,char **,bool,void *);
  bool found=reovim_api_vim_find_runtime_cb(&reovim_api_vim_host,3,names,all,&cookie);
#else
  bool found=find_runtime_cb(3,names,all,&cookie);
#endif
  assert(found);Array result=arena_take_arraybuilder(&arena,&cookie.rv);
  Array out=copy_array(result,NULL);arena_mem_free(arena_finish(&arena));return out;
}
