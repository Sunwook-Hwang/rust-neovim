#include <assert.h>
#include "nvim/api/events.h"
#include "nvim/api/vim.h"
#include "nvim/api/private/helpers.h"
Array api_events_fixture(String event,Object value){
 Error error=ERROR_INIT;Arena arena=ARENA_EMPTY;
 nvim_ui_term_event(0,event,value,&error);
 Array out=arena_array(NULL,3);ADD_C(out,INTEGER_OBJ(error.type));ADD_C(out,error.msg?CSTR_TO_OBJ(error.msg):NIL);api_clear_error(&error);
 Object response=nvim_get_vvar(cstr_as_string("termresponse"),&arena,&error);assert(!ERROR_SET(&error));ADD_C(out,copy_object(response,NULL));arena_mem_free(arena_finish(&arena));return out;
}
void api_events_error_fixture(String message){nvim_error_event(42,2,message);}
