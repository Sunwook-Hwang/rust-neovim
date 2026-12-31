# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Exact source fallbacks, startup ABI and controlled EXITFREE ownership order."""
from pathlib import Path
import json,subprocess,re
from foundations_native import functions,original_source
root=Path(__file__).resolve().parents[1];out=root/'build/options-startup-verify';out.mkdir(exist_ok=True)
original=functions(original_source()/'option.c');native=functions(root/'upstream/neovim/src/nvim/option.c')
for row in json.loads((root/'tests/options_startup.json').read_text()):
 name=row['function']
 fallback=native[name][3].split('\n#else\n',1)[1].rsplit('\n#endif\n',1)[0]
 assert fallback.strip()==original[name][3].strip(),name
program=r'''
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "nvim/reovim_option_startup_defs.h"
#include "nvim/option.h"
#undef kOptCount
#define kOptCount 3
static vimoption_T options[3];
static OptValData variables[3];
static buf_T buffer;
static void *current_buffer=&buffer;
static ReovimOptionHost base;
static ReovimWindowHost windows;
static ReovimValueHost values;
static ReovimOptionLifecycleHost life;
static ReovimOptionInitialHost initial;
static ReovimOptionStartupHost host;
static char empty[]="",*fenc_default,*p_term,*p_ttytype;
static char **clear_strings[]={&fenc_default,&p_term,&p_ttytype};
static unsigned allocated,freed,callbacks;
static void release(void *p){if(p){freed++;free(p);}}
static char *allocate_text(void){allocated++;char *p=malloc(8);memcpy(p,"owned",6);return p;}
static void free_operatorfunc_option(void){assert(callbacks==0);callbacks++;}
static void free_tagfunc_option(void){assert(callbacks==1);callbacks++;}
static void free_findfunc_option(void){assert(callbacks==2);callbacks++;}
#undef XFREE_CLEAR
#define XFREE_CLEAR(p) do {release(p);p=NULL;}while(0)
extern bool reovim_is_option_hidden(int,const ReovimOptionLifecycleHost *);
extern bool reovim_option_is_global_only(int,const ReovimOptionHost *);
extern bool reovim_option_is_window_local(int,const ReovimOptionHost *);
extern OptVal reovim_optval_from_varp(int,void *,const ReovimOptionHost *);
extern void reovim_optval_free(OptVal,const ReovimOptionHost *);
extern void reovim_free_all_options(const ReovimOptionStartupHost *);
extern size_t reovim_option_startup_layout(size_t *,size_t);
#define is_option_hidden(i) reovim_is_option_hidden(i,&life)
#define option_is_global_only(i) reovim_option_is_global_only(i,&base)
#define option_is_window_local(i) reovim_option_is_window_local(i,&base)
#define optval_from_varp(i,p) reovim_optval_from_varp(i,p,&base)
#define optval_free(v) reovim_optval_free(v,&base)
'''
program+=original['free_all_options'][4].replace('void free_all_options(void)','static void reference_free_all_options(void)')+'\n'
fields=re.findall(r'pub (\w+):',(root/'crates/options/src/options/startup.rs').read_text())
assert len(fields)==len(set(fields)) and fields, "expected one host structure with unique fields"
expected=['sizeof(ReovimOptionStartupHost)','_Alignof(ReovimOptionStartupHost)']+['offsetof(ReovimOptionStartupHost,'+name+')'for name in fields]
program+='static void layout(void){size_t expected[]={'+','.join(expected)+r'''};size_t got[sizeof(expected)/sizeof(*expected)];assert(reovim_option_startup_layout(got,sizeof(got)/sizeof(*got))==sizeof(got)/sizeof(*got));assert(memcmp(got,expected,sizeof(got))==0);}
static void configure(void){
 values.free=release;windows.values=&values;windows.current_buf=&current_buffer;
 base.windows=&windows;base.empty=empty;base.option_count=3;base.option_type=offsetof(vimoption_T,type);base.option_scopes=offsetof(vimoption_T,scope_flags);base.option_flags=offsetof(vimoption_T,flags);base.option_immutable=offsetof(vimoption_T,immutable);base.option_default=offsetof(vimoption_T,def_val);base.option_var=offsetof(vimoption_T,var);base.option_scope_indices=offsetof(vimoption_T,scope_idx);base.buffer_changed=offsetof(buf_T,b_changed);
 life.base=&base;life.table=options;life.stride=sizeof(vimoption_T);base.table=&life;
 initial.base=&base;host.initial=&initial;host.free_operator=free_operatorfunc_option;host.free_tag=free_tagfunc_option;host.free_find=free_findfunc_option;host.clear_strings=clear_strings;
}
static unsigned run(unsigned scopes,unsigned hidden,unsigned kind,bool rust){
 memset(options,0,sizeof(options));memset(variables,0,sizeof(variables));allocated=freed=callbacks=0;
 for(int i=0;i<3;i++){
  vimoption_T *o=&options[i];o->type=kind;o->scope_flags=(scopes>>(i*3))&7;o->var=&variables[i];o->def_val.type=kind;
  if(kind==kOptValTypeString){o->def_val.data.string=(String){.data=allocate_text(),.size=5};}
  if(hidden&(1u<<i)){o->immutable=true;o->var=&o->def_val.data;}
  else if(kind==kOptValTypeString){variables[i].string.data=allocate_text();}
 }
 for(int i=0;i<3;i++)*clear_strings[i]=allocate_text();
 if(rust)reovim_free_all_options(&host);else reference_free_all_options();
 assert(callbacks==3&&fenc_default==NULL&&p_term==NULL&&p_ttytype==NULL);
 unsigned result=freed;
 // The original leaves window-global storage to its owner, and does not clear option slots.
 for(int i=0;i<3;i++)if(!(hidden&(1u<<i))&&kind==kOptValTypeString&&option_is_window_local(i)){release(variables[i].string.data);}
 assert(allocated==freed);return result;
}
int main(void){configure();layout();size_t checks=0;
 for(unsigned scopes=0;scopes<512;scopes++)for(unsigned hidden=0;hidden<8;hidden++)for(unsigned kind=0;kind<3;kind++){
  unsigned expected=run(scopes,hidden,kind,false);assert(run(scopes,hidden,kind,true)==expected);checks++;
 }
 printf("%zu original teardown ownership conditions, 24 ABI values and 4 exact fallbacks passed\n",checks);
}
'''
(out/'verify.c').write_text(program)
common=['cc','-std=gnu11','-O2','-fsanitize=address,undefined','-I/opt/homebrew/include']+['-I'+str(root/p)for p in ['build/reovim/src/nvim/auto','upstream/neovim/src', 'tests/retired_headers','build/reovim/include','build/reovim/cmake.config']]
subprocess.run(common+[str(out/'verify.c'),str(root/'build/reovim/rust/release/libreovim_core.a'),'-Wl,-dead_strip','-o',str(out/'verify')],check=True)
subprocess.run([str(out/'verify')],check=True)
