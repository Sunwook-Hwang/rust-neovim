// Actual production ephemeral ranges, read through Native headers, without UI redraw.
#include "nvim/api/extmark.h"
#include "nvim/api/private/helpers.h"
#include "nvim/decoration.h"
#include "nvim/globals.h"
#include "nvim/memory.h"
static win_T *saved_window;
static Array chunks(VirtText text) {
  Array out=arena_array(NULL,text.size);
  for(size_t i=0;i<text.size;i++) {
    VirtTextChunk c=text.items[i];Array row=arena_array(NULL,2);
    ADD_C(row,INTEGER_OBJ(c.hl_id));
    ADD_C(row,c.text?CSTR_TO_OBJ(c.text):NIL);ADD_C(out,ARRAY_OBJ(row));
  }
  return out;
}
void api_extmark_fixture_begin(void) {
  saved_window=decor_state.win;
  decor_redraw_reset(curwin,&decor_state);
}
Array api_extmark_fixture_snapshot(void) {
  Array out=arena_array(NULL,decor_state.slots.size);
  for(size_t i=0;i<decor_state.slots.size;i++) {
    DecorRange *r=&decor_state.slots.items[i].range;
    Array row=arena_array(NULL,14);
    ADD_C(row,INTEGER_OBJ(r->start_row));ADD_C(row,INTEGER_OBJ(r->start_col));
    ADD_C(row,INTEGER_OBJ(r->end_row));ADD_C(row,INTEGER_OBJ(r->end_col));
    ADD_C(row,INTEGER_OBJ(r->ordering));ADD_C(row,INTEGER_OBJ(r->priority_internal));
    ADD_C(row,BOOLEAN_OBJ(r->owned));ADD_C(row,INTEGER_OBJ(r->kind));
    ADD_C(row,INTEGER_OBJ(r->attr_id));ADD_C(row,INTEGER_OBJ(r->draw_col));
    if(r->kind==kDecorKindVirtText || r->kind==kDecorKindVirtLines) {
      DecorVirtText *v=r->data.vt;Array meta=arena_array(NULL,6);
      ADD_C(meta,INTEGER_OBJ(v->flags));ADD_C(meta,INTEGER_OBJ(v->hl_mode));
      ADD_C(meta,INTEGER_OBJ(v->priority));ADD_C(meta,INTEGER_OBJ(v->width));
      ADD_C(meta,INTEGER_OBJ(v->col));ADD_C(meta,INTEGER_OBJ(v->pos));ADD_C(row,ARRAY_OBJ(meta));
      if(r->kind==kDecorKindVirtText) ADD_C(row,ARRAY_OBJ(chunks(v->data.virt_text)));
      else {Array lines=arena_array(NULL,v->data.virt_lines.size);for(size_t j=0;j<v->data.virt_lines.size;j++){Array line=arena_array(NULL,2);ADD_C(line,INTEGER_OBJ(v->data.virt_lines.items[j].flags));ADD_C(line,ARRAY_OBJ(chunks(v->data.virt_lines.items[j].line)));ADD_C(lines,ARRAY_OBJ(line));}ADD_C(row,ARRAY_OBJ(lines));}
    } else if(r->kind==kDecorKindHighlight || r->kind==kDecorKindSign) {
      DecorSignHighlight sh=r->data.sh;
      ADD_C(row,INTEGER_OBJ(sh.flags));ADD_C(row,INTEGER_OBJ(sh.hl_id));
      ADD_C(row,INTEGER_OBJ(sh.text[0]));ADD_C(row,sh.url?CSTR_TO_OBJ(sh.url):NIL);
    } else {
      ADD_C(row,INTEGER_OBJ(r->data.ui.ns_id));ADD_C(row,INTEGER_OBJ(r->data.ui.mark_id));ADD_C(row,INTEGER_OBJ(r->data.ui.pos));
    }
    ADD_C(out,ARRAY_OBJ(row));
  }
  return out;
}
void api_extmark_fixture_finish(void) {
  // Explicit fixture cleanup for kinds that production reset does not release.
  for(size_t i=0;i<decor_state.slots.size;i++) {
    DecorRange *r=&decor_state.slots.items[i].range;
    if(!r->owned)continue;
    if(r->kind==kDecorKindVirtLines) {clear_virtlines(&r->data.vt->data.virt_lines);xfree(r->data.vt);r->owned=false;}
    else if(r->kind==kDecorKindHighlight || r->kind==kDecorKindSign) {xfree((void *)r->data.sh.url);r->data.sh.url=NULL;}
  }
  decor_redraw_reset(curwin,&decor_state);decor_state.win=saved_window;
}
