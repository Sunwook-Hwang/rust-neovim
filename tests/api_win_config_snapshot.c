// Observe actual Native fields that API dictionary serialization does not expose.
#include <assert.h>
#include "nvim/window.h"
#include "nvim/api/private/helpers.h"
Array api_win_config_fixture_snapshot(Window id) {
 Error error=ERROR_INIT;win_T *win=find_window_by_handle(id,&error);assert(win&&!ERROR_SET(&error));
 WinConfig *c=&win->w_config;Array out=arena_array(NULL,32);
 ADD_C(out,INTEGER_OBJ(c->title_width));ADD_C(out,INTEGER_OBJ(c->footer_width));
 ADD_C(out,INTEGER_OBJ(c->title_chunks.size));ADD_C(out,INTEGER_OBJ(c->footer_chunks.size));
 ADD_C(out,BOOLEAN_OBJ(c->border));ADD_C(out,BOOLEAN_OBJ(c->shadow));
 ADD_C(out,BOOLEAN_OBJ(c->title));ADD_C(out,BOOLEAN_OBJ(c->footer));
 ADD_C(out,INTEGER_OBJ(c->anchor));ADD_C(out,INTEGER_OBJ(c->relative));
 ADD_C(out,INTEGER_OBJ(c->_cmdline_offset));ADD_C(out,BOOLEAN_OBJ(win->w_floating));
 for(size_t i=0;i<8;i++){ADD_C(out,CSTR_TO_OBJ(c->border_chars[i]));ADD_C(out,INTEGER_OBJ(c->border_hl_ids[i]));}
 return out;
}
