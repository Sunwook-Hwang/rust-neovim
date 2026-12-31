// Preserve Object tags and explicit channel context before Lua conversion.
#include <assert.h>
#include "nvim/api/options.h"
#include "nvim/api/private/helpers.h"
Array api_option_fixture_types(void) {
 Array out=arena_array(NULL,20);Dict(option) opts={0};
 Object values[]={BUFFER_OBJ(1),WINDOW_OBJ(1),TABPAGE_OBJ(1),FLOAT_OBJ(1.5),INTEGER_OBJ(3)};
 for(size_t i=0;i<5;i++) {
  Error error=ERROR_INIT;
  nvim_set_option_value(49,cstr_as_string("shiftwidth"),values[i],&opts,&error);
  ADD_C(out,INTEGER_OBJ(error.type));ADD_C(out,error.msg?CSTR_TO_OBJ(error.msg):NIL);api_clear_error(&error);
 }
 Arena arena=ARENA_EMPTY;Error error=ERROR_INIT;
 Dict info=nvim_get_option_info2(cstr_as_string("shiftwidth"),&opts,&arena,&error);assert(!ERROR_SET(&error));
 for(size_t i=0;i<info.size;i++)if(!strcmp(info.items[i].key.data,"last_set_chan"))ADD_C(out,INTEGER_OBJ(info.items[i].value.data.integer));
 arena_mem_free(arena_finish(&arena));return out;
}
