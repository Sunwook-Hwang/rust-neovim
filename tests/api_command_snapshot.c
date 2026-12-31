// Exercise integer extrema and Native extension tags before Lua number conversion.
#include <assert.h>
#include <stdint.h>
#include "nvim/api/command.h"
#include "keysets_defs.generated.h"
#include "nvim/api/private/helpers.h"
Array api_command_fixture_types(void) {
  Array out=arena_array(NULL,24);
  Object values[]={INTEGER_OBJ(INT64_MIN),INTEGER_OBJ(INT64_MAX),INTEGER_OBJ(0),
    BUFFER_OBJ(-42),WINDOW_OBJ(17),TABPAGE_OBJ(23),BOOLEAN_OBJ(true),
    BOOLEAN_OBJ(false),FLOAT_OBJ(1.5),NIL};
  for(size_t i=0;i<sizeof(values)/sizeof(*values);i++) {
    Arena arena=ARENA_EMPTY;Error error=ERROR_INIT;
    Dict(cmd) cmd={0};Dict(cmd_opts) opts={.output=true};
    cmd.cmd=cstr_as_string("echo");cmd.args=(Array){.size=1,.capacity=1,.items=&values[i]};
    cmd.is_set__cmd_=(1ULL<<KEYSET_OPTIDX_cmd__cmd)|(1ULL<<KEYSET_OPTIDX_cmd__args);
    String result=nvim_cmd(49,&cmd,&opts,&arena,&error);
    ADD_C(out,INTEGER_OBJ(error.type));
    ADD_C(out,error.msg?CSTR_TO_OBJ(error.msg):STRING_OBJ(copy_string(result,NULL)));
    api_clear_error(&error);arena_mem_free(arena_finish(&arena));
  }
  return out;
}
