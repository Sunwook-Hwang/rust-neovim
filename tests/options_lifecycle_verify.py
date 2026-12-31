# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Check original lifecycle source fallbacks, native ABI and controlled state/ownership."""
from pathlib import Path
import json,re,subprocess,sys
from foundations_native import functions,original_source
root=Path(__file__).resolve().parents[1];out=root/'build/options-lifecycle-verify';out.mkdir(exist_ok=True)
manifest=json.loads((root/'tests/options_lifecycle.json').read_text());native=root/'upstream/neovim/src/nvim';f=functions(native/'option.c');original=functions(original_source()/'option.c')
for row in manifest:
 body=f[row['function']][3];fallback=body.split('\n#else\n',1)[1].rsplit('\n#endif\n',1)[0];assert fallback.strip()==original[row['function']][3].strip(),row
names=['get_option','get_opt_idx','option_get_type','option_has_type','option_scope_idx','get_option_flags','get_option_sctx','option_is_global_local','option_was_set','reset_option_was_set','is_option_hidden','get_bkc_flags','get_ve_flags','get_sidescrolloff_value','redraw_titles','did_set_langremap','did_set_langnoremap','alloc_options_default','change_option_default','set_string_default','set_init_tablocal','set_iminsert_global','set_imsearch_global','reset_modifiable','set_title_defaults']
program=r'''
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "nvim/reovim_option_lifecycle_defs.h"
#include "nvim/option.h"
#include "nvim/option_vars.h"
#include "nvim/math.h"
#undef kOptCount
#define kOptCount 3
#define kOptTitle 0
#define kOptIcon 1
#define kOptModifiable 2
#define kOptCmdheight 1
static vimoption_T original_table[3];
static win_T window;
static buf_T buffer;
static win_T *current_window=&window;
static buf_T *current_buffer=&buffer;
static int lang_remap,lang_no_remap,modifiable,title,icon;
static bool need_title,tabline;
static unsigned backup_flags,virtual_flags;
static OptInt side_scroll,insert_mode,search_mode,command_height;
static char empty[]="";
static char borrowed[]="borrowed";
static ReovimOptionHost base;
static ReovimWindowHost windows;
static ReovimValueHost values;
static ReovimOptionLifecycleHost host;
static size_t allocated,freed;
static void *allocate(size_t n) {allocated++;return malloc(n);}
static void release(void *p) {if(p){freed++;free(p);}}
extern OptVal reovim_optval_copy(OptVal,const ReovimOptionHost *);
extern void reovim_optval_free(OptVal,const ReovimOptionHost *);
#define optval_copy(v) reovim_optval_copy(v,&base)
#define optval_free(v) reovim_optval_free(v,&base)
#define xstrdup(v) duplicate(v)
String cstr_as_string(const char *s) {return (String){.data=(char *)s,.size=s?strlen(s):0};}
static char *duplicate(const char *s) {size_t n=strlen(s)+1;char *p=allocate(n);memcpy(p,s,n);return p;}
#define is_power_of_two(v) ((v)!=0&&((v)&((v)-1))==0)
'''
# Shared pre-existing copy/free services isolate the new lifecycle bodies.
renames={'options':'original_table','curbuf':'current_buffer','curwin':'current_window','p_lrm':'lang_remap','p_lnr':'lang_no_remap','p_ma':'modifiable','p_title':'title','p_icon':'icon','p_siso':'side_scroll','p_iminsert':'insert_mode','p_imsearch':'search_mode','p_ch':'command_height','need_maketitle':'need_title','redraw_tabline':'tabline','bkc_flags':'backup_flags','ve_flags':'virtual_flags'}
for name in names:renames[name]='reference_'+name
for name in names:
 body=original[name][4]
 for source,target in renames.items():body=re.sub(r'\b'+source+r'\b',target,body)
 program+=body+'\n'
 # Keep the native declaration of each Rust entry, taken from the real bridge.
 decl=re.search(r'extern (.*?);',f[name][3],re.S);assert decl,name
 program+='extern '+decl[1]+';\n'
program+=r'''
extern size_t reovim_option_lifecycle_layout(size_t *,size_t);
static void layout(void) {size_t expected[]={sizeof(ReovimOptionLifecycleHost),_Alignof(ReovimOptionLifecycleHost),offsetof(ReovimOptionLifecycleHost,table),offsetof(ReovimOptionLifecycleHost,stride),offsetof(ReovimOptionLifecycleHost,base),offsetof(ReovimOptionLifecycleHost,backup_flags),offsetof(ReovimOptionLifecycleHost,virtual_flags),offsetof(ReovimOptionLifecycleHost,virtual_mask),offsetof(ReovimOptionLifecycleHost,side_scroll),offsetof(ReovimOptionLifecycleHost,window_side_scroll),offsetof(ReovimOptionLifecycleHost,window_options),offsetof(ReovimOptionLifecycleHost,window_all_options),offsetof(ReovimOptionLifecycleHost,window_blend),offsetof(ReovimOptionLifecycleHost,window_floating),offsetof(ReovimOptionLifecycleHost,window_shadow),offsetof(ReovimOptionLifecycleHost,window_blending),offsetof(ReovimOptionLifecycleHost,language_remap),offsetof(ReovimOptionLifecycleHost,language_no_remap),offsetof(ReovimOptionLifecycleHost,autochdir),offsetof(ReovimOptionLifecycleHost,clear_search),offsetof(ReovimOptionLifecycleHost,make_title),offsetof(ReovimOptionLifecycleHost,no_screen),offsetof(ReovimOptionLifecycleHost,title_index),offsetof(ReovimOptionLifecycleHost,icon_index),offsetof(ReovimOptionLifecycleHost,command_height_index),offsetof(ReovimOptionLifecycleHost,title),offsetof(ReovimOptionLifecycleHost,icon),offsetof(ReovimOptionLifecycleHost,command_height)};size_t got[sizeof(expected)/sizeof(*expected)];assert(reovim_option_lifecycle_layout(got,sizeof(got)/sizeof(*got))==sizeof(got)/sizeof(*got));assert(memcmp(got,expected,sizeof(got))==0);}
static void configure(void) {
 memset(&base,0,sizeof(base));memset(&windows,0,sizeof(windows));memset(&values,0,sizeof(values));
 values.malloc=allocate;values.free=release;windows.values=&values;windows.current_buf=(void **)&current_buffer;windows.current_win=(void **)&current_window;
 base.windows=&windows;base.empty=empty;base.option_count=3;base.option_type=offsetof(vimoption_T,type);base.option_scopes=offsetof(vimoption_T,scope_flags);base.option_flags=offsetof(vimoption_T,flags);base.option_immutable=offsetof(vimoption_T,immutable);base.option_default=offsetof(vimoption_T,def_val);base.option_var=offsetof(vimoption_T,var);base.option_context=offsetof(vimoption_T,script_ctx);base.option_scope_indices=offsetof(vimoption_T,scope_idx);
 base.buffer_backup_flags=offsetof(buf_T,b_bkc_flags);base.window_virtual_flags=offsetof(win_T,w_ve_flags);base.need_title=&need_title;base.tabline_redraw=&tabline;
 base.buffer_insert_mode=offsetof(buf_T,b_p_iminsert);base.buffer_search_mode=offsetof(buf_T,b_p_imsearch);base.insert_mode_global=&insert_mode;base.search_mode_global=&search_mode;base.modifiable_global=&modifiable;base.buffer_modifiable=offsetof(buf_T,b_p_ma);
 host=(ReovimOptionLifecycleHost){.base=&base,.table=original_table,.stride=sizeof(vimoption_T),.backup_flags=&backup_flags,.virtual_flags=&virtual_flags,.virtual_mask=kOptVeFlagNone|kOptVeFlagNoneU,.side_scroll=&side_scroll,.window_side_scroll=offsetof(win_T,w_p_siso),.language_remap=&lang_remap,.language_no_remap=&lang_no_remap,.title_index=0,.icon_index=1,.command_height_index=1,.title=&title,.icon=&icon,.command_height=&command_height};base.table=&host;
}
int main(void) {
 configure();layout();size_t checks=0;
 for(int i=0;i<3;i++)for(unsigned flags=0;flags<512;flags++)for(int scopes=0;scopes<8;scopes++)for(int kind=0;kind<4;kind++) {
  vimoption_T *o=&original_table[i];memset(o,0,sizeof(*o));o->flags=flags;o->type=kind;o->scope_flags=scopes;o->immutable=(flags&1)!=0;o->var=(flags&2)?(void *)&o->def_val.data:(void *)&modifiable;for(int j=0;j<3;j++)o->scope_idx[j]=j-1;
  assert(reovim_get_option(i,&host)==reference_get_option(i));assert(reovim_get_opt_idx(o,&host)==reference_get_opt_idx(o));assert(reovim_option_get_type(i,&host)==reference_option_get_type(i));assert(reovim_option_has_type(i,kind,&host)==reference_option_has_type(i,kind));assert(reovim_get_option_flags(i,&host)==reference_get_option_flags(i));assert(reovim_get_option_sctx(i,&host)==reference_get_option_sctx(i));assert(reovim_option_is_global_local(i,&host)==reference_option_is_global_local(i));assert(reovim_option_was_set(i,&host)==reference_option_was_set(i));assert(reovim_is_option_hidden(i,&host)==reference_is_option_hidden(i));for(int j=0;j<3;j++)assert(reovim_option_scope_idx(i,j,&host)==reference_option_scope_idx(i,j));reference_reset_option_was_set(i);unsigned expected=o->flags;o->flags=flags;reovim_reset_option_was_set(i,&host);assert(o->flags==expected);checks+=13;
 }
 assert(reovim_get_option_flags(-1,&host)==0);assert(!reovim_option_has_type(-1,0,&host));assert(!reovim_option_is_global_local(-1,&host));assert(!reovim_is_option_hidden(-1,&host));checks+=4;
 for(unsigned local=0;local<64;local++)for(unsigned global=0;global<64;global++) {
  buffer.b_bkc_flags=local;backup_flags=global;window.w_ve_flags=local;virtual_flags=global;
  assert(reovim_get_bkc_flags(&buffer,&host)==reference_get_bkc_flags(&buffer));assert(reovim_get_ve_flags(&window,&host)==reference_get_ve_flags(&window));checks+=2;
 }
 for(int n=-20;n<20;n++) {window.w_p_siso=n;side_scroll=7;assert(reovim_get_sidescrolloff_value(&window,&host)==reference_get_sidescrolloff_value(&window));buffer.b_p_iminsert=n;buffer.b_p_imsearch=n;reference_set_iminsert_global(&buffer);OptInt expect=insert_mode;insert_mode=0;reovim_set_iminsert_global(&buffer,&host);assert(insert_mode==expect);reference_set_imsearch_global(&buffer);expect=search_mode;search_mode=0;reovim_set_imsearch_global(&buffer,&host);assert(search_mode==expect);checks+=3;}
 for(int n=-2;n<=2;n++) {lang_remap=n;reference_did_set_langremap(NULL);int expected=lang_no_remap;lang_no_remap=123;assert(reovim_did_set_langremap(NULL,&host)==NULL);assert(lang_no_remap==expected);lang_no_remap=n;reference_did_set_langnoremap(NULL);expected=lang_remap;lang_remap=123;assert(reovim_did_set_langnoremap(NULL,&host)==NULL);assert(lang_remap==expected);checks+=2;}
 need_title=tabline=false;reovim_redraw_titles(&host);assert(need_title&&tabline);checks++;
 for(int rust=0;rust<2;rust++) {
  memset(original_table,0,sizeof(original_table));allocated=freed=0;
  original_table[0].def_val=(OptVal){.type=kOptValTypeString,.data.string={.data="default",.size=7}};original_table[1].def_val=(OptVal){.type=kOptValTypeNumber,.data.number=42};original_table[2].def_val=(OptVal){.type=kOptValTypeBoolean,.data.boolean=1};
  if(rust)reovim_alloc_options_default(&host);else reference_alloc_options_default();assert(allocated==1&&freed==0);assert(strcmp(original_table[0].def_val.data.string.data,"default")==0);
  if(rust)reovim_set_string_default(0,borrowed,false,&host);else reference_set_string_default(0,borrowed,false);assert(allocated==2&&freed==1);assert(original_table[0].def_val.data.string.data!=borrowed);
  char *owned=duplicate("owned");if(rust)reovim_set_string_default(0,owned,true,&host);else reference_set_string_default(0,owned,true);assert(original_table[0].def_val.data.string.data==owned);
  if(rust)reovim_set_init_tablocal(&host);else reference_set_init_tablocal();assert(command_height==42);
  title=icon=1;original_table[0].flags=0;original_table[1].flags=kOptFlagWasSet;if(rust)reovim_set_title_defaults(&host);else reference_set_title_defaults();assert(title==0&&icon==1);
  buffer.b_p_ma=modifiable=1;if(rust)reovim_reset_modifiable(&host);else reference_reset_modifiable();assert(buffer.b_p_ma==0&&modifiable==0&&original_table[2].def_val.data.boolean==0);assert(allocated==freed);checks+=9;
 }
 printf("%zu lifecycle state/ownership comparisons passed; all 43 exact C fallbacks checked\n",checks);
}
'''
(out/'verify.c').write_text(program)
command=['cc','-std=gnu11','-O1','-g','-fsanitize=address,undefined','-I/opt/homebrew/include']+['-I'+str(root/p)for p in ['build/reovim/src/nvim/auto','upstream/neovim/src', 'tests/retired_headers','build/reovim/include','build/reovim/cmake.config']]+[str(out/'verify.c'),str(root/'build/reovim/rust/release/libreovim_core.a'),'-Wl,-dead_strip','-o',str(out/'verify')]
subprocess.run(command,check=True);subprocess.run([str(out/'verify')],check=True)
