// Function-level RemoteUI bytes and temporary registry contracts; no redraw workload.
#include <assert.h>
#include <stdlib.h>
#include "nvim/api/ui.h"
#include "nvim/api/vim.h"
#include "nvim/api/private/helpers.h"
#include "nvim/grid.h"
#include "nvim/highlight.h"
#include "nvim/memory.h"
#include "nvim/msgpack_rpc/packer.h"
#include "nvim/ui_defs.h"
static void unexpected_flush(PackerBuffer *buffer) { (void)buffer; abort(); }
Array api_ui_fixture_bytes(int kind,int variant,int size) {
  RemoteUI ui={0};ui.rgb=(variant&1)!=0;ui.ui_ext[kUILinegrid]=(variant&2)!=0;
  ui.ui_ext[kUIHlState]=(variant&4)!=0;ui.ui_ext[kUIWildmenu]=(variant&8)!=0;
  ui.width=120;ui.height=40;ui.channel_id=0;ui.client_col=-1;ui.stdout_tty=true;
  ui.packer=(PackerBuffer){.startptr=alloc_block(),.packer_flush=unexpected_flush,.anydata=&ui};
  assert(ui.packer.startptr);ui.packer.ptr=ui.packer.startptr;ui.packer.endptr=ui.packer.startptr+UI_BUF_SIZE;
  if(kind==0) {
    remote_ui_grid_clear(&ui,1);remote_ui_grid_resize(&ui,1,120,40);
    remote_ui_grid_scroll(&ui,1,2,10,3,80,-2,1);remote_ui_default_colors_set(&ui,-1,-1,-1,4,5);
    HlAttrs rgb=HLATTRS_INIT,cterm=HLATTRS_INIT;rgb.rgb_ae_attr=HL_BOLD;rgb.rgb_fg_color=0x123456;
    remote_ui_hl_attr_define(&ui,7,rgb,cterm,(Array)ARRAY_DICT_INIT);
    remote_ui_grid_cursor_goto(&ui,1,4,6);remote_ui_cursor_goto(&ui,5,7);remote_ui_cursor_goto(&ui,5,7);
    remote_ui_put(&ui,"한");remote_ui_ui_send(&ui,cstr_as_string("data\n"));
  } else if(kind==1) {
    assert(size>=0&&size<=120);schar_T chunk[120];sattr_T attrs[120];
    const char *text[]={"x"," ","한","é"};
    for(int i=0;i<size;i++){chunk[i]=schar_from_str(text[(i/(1+(variant%4)))%4]);attrs[i]=(i/3)%3;}
    remote_ui_raw_line(&ui,1,2,3,3+size,3+size+(variant%3),variant%2,(variant&4)?kLineFlagWrap:0,chunk,attrs);
  } else if(kind<=4) {
    Object entry_items[]={INTEGER_OBJ(variant%2),CSTR_AS_OBJ("text")};Array entry={.size=2,.capacity=2,.items=entry_items};
    Object contents_items[]={ARRAY_OBJ(entry)};Array contents={.size=1,.capacity=1,.items=contents_items};
    Object args_items[]={ARRAY_OBJ(contents),INTEGER_OBJ(1),INTEGER_OBJ(2),CSTR_AS_OBJ(":"),INTEGER_OBJ(0),INTEGER_OBJ(0)};
    Array args={.size=6,.capacity=6,.items=args_items};
    if(kind==3){Object block_items[]={ARRAY_OBJ(contents),ARRAY_OBJ(contents)};Array block={.size=2,.capacity=2,.items=block_items};Object block_arg=ARRAY_OBJ(block);Array block_args={.size=1,.capacity=1,.items=&block_arg};remote_ui_event(&ui,"cmdline_block_show",block_args);}
    else if(kind==4){args.size=1;remote_ui_event(&ui,"cmdline_block_append",args);}
    else remote_ui_event(&ui,"cmdline_show",args);
  } else {
    ui.ui_ext[kUIPopupmenu]=(variant&1)!=0;
    Object item_items[]={CSTR_AS_OBJ("word"),CSTR_AS_OBJ("kind"),CSTR_AS_OBJ("menu"),CSTR_AS_OBJ("info")};Array item={.size=4,.capacity=4,.items=item_items};
    Object items[]={ARRAY_OBJ(item),ARRAY_OBJ(item)};Array entries={.size=2,.capacity=2,.items=items};
    Object show_items[]={ARRAY_OBJ(entries),INTEGER_OBJ(variant%2?-1:1),INTEGER_OBJ(2),INTEGER_OBJ(3),INTEGER_OBJ(variant%4?-1:1)};
    Array show={.size=5,.capacity=5,.items=show_items};remote_ui_event(&ui,"popupmenu_show",show);
    Object selected=INTEGER_OBJ(0);Array select={.size=1,.capacity=1,.items=&selected};remote_ui_event(&ui,"popupmenu_select",select);
    remote_ui_event(&ui,"popupmenu_hide",(Array)ARRAY_DICT_INIT);
    remote_ui_stop(&ui);
  }
  // A change of event patches the preceding event's call-count using actual prepare/flush_event.
  remote_ui_grid_clear(&ui,1);
  Array out=arena_array(NULL,8);
  ADD_C(out,STRING_OBJ(cbuf_to_string(ui.packer.startptr,(size_t)(ui.packer.ptr-ui.packer.startptr))));
  ADD_C(out,INTEGER_OBJ(ui.nevents));ADD_C(out,INTEGER_OBJ(ui.ncalls));ADD_C(out,INTEGER_OBJ(ui.ncells_pending));
  ADD_C(out,INTEGER_OBJ(ui.client_row));ADD_C(out,INTEGER_OBJ(ui.client_col));ADD_C(out,INTEGER_OBJ(ui.hl_id));
  free_block(ui.packer.startptr);return out;
}
static void controller_error(Array *out,Error *error) {
  ADD_C(*out,INTEGER_OBJ(error->type));ADD_C(*out,error->msg?CSTR_TO_OBJ(error->msg):NIL);api_clear_error(error);
}
Array api_ui_fixture_controller(int kind,int variant) {
  uint64_t channel=75+(uint64_t)variant;Array out=arena_array(NULL,64);Error error=ERROR_INIT;
  Object enabled=BOOLEAN_OBJ(true);KeyValuePair pair={.key=cstr_as_string("ext_linegrid"),.value=enabled};Dict options={.size=1,.capacity=1,.items=&pair};
  if(kind==3){
    const char *names[]={"rgb","ext_hlstate","ext_multigrid","ext_messages","ext_wildmenu","ext_popupmenu","unknown","term_name"};
    pair.key=cstr_as_string(names[variant%8]);pair.value=variant<8?BOOLEAN_OBJ(true):BUFFER_OBJ(0);
  }
  if(kind==4){
    for(int i=0;i<17;i++){nvim_ui_attach(900+(uint64_t)i,80,24,options,&error);controller_error(&out,&error);}
    Arena arena=ARENA_EMPTY;Array uis=nvim_list_uis(&arena);ADD_C(out,copy_object(ARRAY_OBJ(uis),NULL));arena_mem_free(arena_finish(&arena));
    for(int i=0;i<16;i++){nvim_ui_detach(900+(uint64_t)i,&error);assert(!ERROR_SET(&error));}
    return out;
  }
  if(kind==5)ui_attach(channel,80,24,variant%2!=0,&error);else nvim_ui_attach(channel,80,24,options,&error);controller_error(&out,&error);
  if(kind==0) {
    nvim_ui_attach(channel,80,24,options,&error);controller_error(&out,&error);
    nvim_ui_try_resize(channel,variant%3==0?0:100,variant%3==1?0:30,&error);controller_error(&out,&error);
    nvim_ui_try_resize_grid(channel,variant%2?1:999999,80,24,&error);controller_error(&out,&error);
    nvim_ui_set_focus(channel,variant%2!=0,&error);controller_error(&out,&error);
    remote_ui_wait_for_attach();
  } else if(kind==1) {
    const char *names[]={"override","rgb","term_name","term_colors","stdin_fd","stdin_tty","stdout_tty","ext_linegrid","ext_popupmenu","popupmenu_external","ext_messages","missing"};
    Object values[]={BOOLEAN_OBJ(variant%2!=0),INTEGER_OBJ(variant%2?-1:256),CSTR_AS_OBJ("fixture-terminal"),FLOAT_OBJ(1.5),BUFFER_OBJ(0),NIL};
    for(size_t i=0;i<sizeof(names)/sizeof(*names);i++) {
      Object value=values[(i+(size_t)variant)%6];nvim_ui_set_option(channel,cstr_as_string(names[i]),value,&error);controller_error(&out,&error);
    }
  } else if(kind==2) {
    nvim_ui_pum_set_height(channel,variant%2?4:0,&error);controller_error(&out,&error);
    nvim_ui_pum_set_bounds(channel,variant%2?4:-1,2,1.5,-2.5,&error);controller_error(&out,&error);
    nvim_ui_set_option(channel,cstr_as_string("ext_popupmenu"),BOOLEAN_OBJ(true),&error);controller_error(&out,&error);
    nvim_ui_pum_set_height(channel,variant%2?4:0,&error);controller_error(&out,&error);
    nvim_ui_pum_set_bounds(channel,variant%2?4:-1,2,1.5,-2.5,&error);controller_error(&out,&error);
    remote_ui_connect(channel,"fixture-server",&error);controller_error(&out,&error);
    nvim_ui_send(channel,cstr_as_string("contents"),&error);controller_error(&out,&error);
  }
  // Capture registry metadata via Native API before cleanup. Caller frees copied nested objects.
  Arena arena=ARENA_EMPTY;Array uis=nvim_list_uis(&arena);
  ADD_C(out,copy_object(ARRAY_OBJ(uis),NULL));arena_mem_free(arena_finish(&arena));
  if(kind==6)remote_ui_disconnect(channel,&error,true);else nvim_ui_detach(channel,&error);controller_error(&out,&error);
  nvim_ui_detach(channel,&error);controller_error(&out,&error);
  return out;
}
