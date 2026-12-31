// Actual API result tags before Lua's handle-to-number conversion.
#include <assert.h>
#include <string.h>
#include "nvim/window.h"
#include "nvim/api/tabpage.h"
#include "nvim/api/window.h"
#include "nvim/api/private/helpers.h"
Array api_window_fixture_tags(Tabpage id) {
 Arena arena=ARENA_EMPTY;Error error=ERROR_INIT;
 Array windows=nvim_tabpage_list_wins(id,&arena,&error);assert(!ERROR_SET(&error));
 Array out=arena_array(NULL,windows.size*2);
 for(size_t i=0;i<windows.size;i++){ADD_C(out,INTEGER_OBJ(windows.items[i].type));ADD_C(out,INTEGER_OBJ(windows.items[i].data.integer));}
 arena_mem_free(arena_finish(&arena));return out;
}
Array api_window_fixture_cursor(Window id) {
 Object values[]={WINDOW_OBJ(id),INTEGER_OBJ(0)};
 Array pos={.size=2,.capacity=2,.items=values};Error error=ERROR_INIT;
 nvim_win_set_cursor(id,pos,&error);Array out=arena_array(NULL,2);
 ADD_C(out,INTEGER_OBJ(error.type));ADD_C(out,error.msg?CSTR_TO_OBJ(error.msg):NIL);
 api_clear_error(&error);return out;
}

Array api_window_fixture_field_widths(Window id) {
 Error error=ERROR_INIT;win_T *win=find_window_by_handle(id,&error);assert(win&&!ERROR_SET(&error));
 int prior=win->w_hl_needs_update;win->w_hl_needs_update=0x12345678;
 nvim_win_set_hl_ns(id,0,&error);assert(!ERROR_SET(&error));int updated=win->w_hl_needs_update;win->w_hl_needs_update=prior;
 _Static_assert(sizeof(win->w_locked)==1 && sizeof(win->w_hl_needs_update)==sizeof(int),"Actual Native field widths");
 _Static_assert(offsetof(win_T,w_frame)-offsetof(win_T,w_locked)>3,"Lock padding fixture");
 bool locked=win->w_locked;unsigned char *padding=(unsigned char *)&win->w_locked+1;unsigned char saved[3];memcpy(saved,padding,3);memset(padding,0x7f,3);
 win->w_locked=false;int unlocked=win_locked(win);win->w_locked=true;int blocked=win_locked(win);
 memcpy(padding,saved,3);win->w_locked=locked;
 Array out=arena_array(NULL,3);ADD_C(out,INTEGER_OBJ(updated));ADD_C(out,INTEGER_OBJ(unlocked));ADD_C(out,INTEGER_OBJ(blocked));return out;
}
