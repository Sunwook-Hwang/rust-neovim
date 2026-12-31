// Preserve buffer extension tags and invalid Lua references before Lua API conversion.
#include <assert.h>
#include "nvim/api/autocmd.h"
#include "nvim/api/private/helpers.h"
#include "nvim/lua/executor.h"
#include "keysets_defs.generated.h"
Array api_autocmd_fixture_types(void) {
  Array out=arena_array(NULL,32);
  Object values[]={BUFFER_OBJ(0),INTEGER_OBJ(0),WINDOW_OBJ(0),TABPAGE_OBJ(0),FLOAT_OBJ(1.5),NIL};
  for(size_t i=0;i<sizeof(values)/sizeof(*values);i++) {
    Arena arena=ARENA_EMPTY;Error error=ERROR_INIT;Dict(get_autocmds) opts={0};
    opts.buf=values[i];opts.is_set__get_autocmds_=1ULL<<KEYSET_OPTIDX_get_autocmds__buf;
    Array result=nvim_get_autocmds(&opts,&arena,&error);
    ADD_C(out,INTEGER_OBJ(error.type));ADD_C(out,error.msg?CSTR_TO_OBJ(error.msg):NIL);ADD_C(out,INTEGER_OBJ(result.size));
    api_clear_error(&error);arena_mem_free(arena_finish(&arena));
  }
  for(int ref=LUA_NOREF;ref<=LUA_REFNIL;ref++) {
    Arena arena=ARENA_EMPTY;Error error=ERROR_INIT;Dict(create_autocmd) opts={0};
    opts.callback=LUAREF_OBJ(ref);opts.is_set__create_autocmd_=1ULL<<KEYSET_OPTIDX_create_autocmd__callback;
    Integer result=nvim_create_autocmd(49,CSTR_AS_OBJ("User"),&opts,&arena,&error);
    ADD_C(out,INTEGER_OBJ(error.type));ADD_C(out,error.msg?CSTR_TO_OBJ(error.msg):NIL);ADD_C(out,INTEGER_OBJ(result));
    assert(opts.callback.data.luaref==ref);
    api_clear_error(&error);arena_mem_free(arena_finish(&arena));
  }
  return out;
}
