# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Exact original registry controllers and ordered allocation/Lua ownership traces."""
from pathlib import Path
import json,re,subprocess
from foundations_native import functions,original_source
root=Path(__file__).resolve().parents[1];out=root/'build/user-registry-verify';out.mkdir(exist_ok=True)
ref=original_source();original=functions(ref/'usercmd.c');native=functions(root/'upstream/neovim/src/nvim/usercmd.c');names=['get_user_commands','expand_user_command_name','get_user_command_name','get_user_cmd_addr_type','free_ucmd','uc_clear','ex_comclear','ex_delcommand','uc_add_command']
for name in names:assert native[name][3].split('\n#else\n',1)[1].rsplit('\n#endif\n',1)[0].strip()==original[name][3].strip(),name
source=(ref/'usercmd.c').read_text();a=source.index('static struct {\n  cmd_addr_T expand;');tables=source[a:source.index('};',a)+2]
program=r'''
#include <assert.h>
#include <inttypes.h>
#include <luajit-2.1/lauxlib.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "auto/config.h"
#include "nvim/ascii_defs.h"
#include "nvim/buffer_defs.h"
#include "nvim/usercmd.h"
#include "nvim/window.h"
#include "nvim/garray.h"
#include "nvim/reovim_user_command_defs.h"
#include "nvim/reovim_window_control_defs.h"
#define _(s) (s)
#define ucmds fixture_commands
#define prevwin_curwin controlled_prevwin
#define replace_termcodes controlled_termcodes
#define xstrdup controlled_duplicate
#define xstrnsave controlled_bounded
#define xfree controlled_free
#define xrealloc controlled_realloc
#define ga_init controlled_array_init
#define ga_clear controlled_array_clear
#define ga_grow controlled_array_grow
#define api_free_luaref controlled_lua_free
#define nlua_set_sctx controlled_set_context
#define NLUA_CLEAR_REF(x) do {if ((x)!=LUA_NOREF){api_free_luaref(x);(x)=LUA_NOREF;}}while(0)
#define SOURCING_LNUM 17
static const char *e_no_such_user_defined_command_in_current_buffer_str="E1237: No such user-defined command in current buffer: %s";
static const char *e_no_such_user_defined_command_str="E184: No such user-defined command: %s";
static garray_T ucmds;
static buf_T buffer,alternate;
static buf_T *curbuf;
static win_T window;
static sctx_T current_sctx;
static char *p_cpo="";
static const char *skipwhite(const char *p){while(ascii_iswhite(*p))p++;return p;}
static ReovimAllocationHost allocation;
static ReovimArrayHost arrays;
static ReovimAttributeHost attributes;
static ReovimRegistryHost host;
static win_T *prevwin_curwin(void){return &window;}
static char log_buffer[1048576];static size_t logged;static int allocated,freed;
static void trace(const char *format,...){va_list ap;va_start(ap,format);logged+=vsnprintf(log_buffer+logged,sizeof(log_buffer)-logged,format,ap);va_end(ap);assert(logged<sizeof(log_buffer));}
static void *allocate(size_t n){allocated++;trace("malloc:%zu;",n);return malloc(n);}
static void *xrealloc(void *p,size_t n){if(!p)allocated++;trace("realloc:%zu;",n);return realloc(p,n);}
static void xfree(void *p){trace("free:%d;",p!=NULL);if(p)freed++;free(p);}
static char *xstrdup(const char *s){size_t n=strlen(s)+1;char *p=allocate(n);memcpy(p,s,n);return p;}
static char *xstrnsave(const char *s,size_t n){char *p=allocate(n+1);strncpy(p,s,n);p[n]=0;return p;}
static bool fallback_termcodes;
static char *replace_termcodes(const char *s,size_t n,char **out,int sid,int flags,bool *did,const char *cpo){assert(sid==0&&flags==0&&did==NULL&&strcmp(cpo,"")==0&&strlen(s)==n);trace("termcodes:%s;",s);if(fallback_termcodes)return NULL;*out=xstrdup(s);return *out;}
static void api_free_luaref(int ref){trace("lua:%d;",ref);}
static void nlua_set_sctx(sctx_T *ctx){trace("context:%d:%d:%d:%" PRIu64 ";",ctx->sc_sid,ctx->sc_seq,ctx->sc_lnum,ctx->sc_chan);ctx->sc_chan=700;}
static void semsg(const char *fmt,const char *text){char message[512];snprintf(message,sizeof(message),fmt,text);trace("error:%s;",message);}
static void ga_init(garray_T *a,int item,int grow){*a=(garray_T){.ga_itemsize=item,.ga_growsize=grow};}
static void ga_clear(garray_T *a){xfree(a->ga_data);a->ga_data=NULL;a->ga_len=a->ga_maxlen=0;}
static void ga_grow(garray_T *a,int n){if(a->ga_maxlen-a->ga_len>=n)return;n=n>a->ga_growsize?n:a->ga_growsize;n=n>a->ga_len/2?n:a->ga_len/2;int maximum=a->ga_len+n;size_t old=(size_t)a->ga_itemsize*a->ga_maxlen,size=(size_t)a->ga_itemsize*maximum;char *p=xrealloc(a->ga_data,size);memset(p+old,0,size-old);a->ga_maxlen=maximum;a->ga_data=p;}
static win_T *current_window=&window,*previous_window;static int command_window_type;
static ReovimOptionHost options;static ReovimCommandBoundaryHost commandline;static ReovimWindowHost windows;static ReovimWindowControlHost control;
static int sourcing_line(void){return SOURCING_LNUM;}
static void report_error(int kind,const char *name){if(kind==0)semsg("E174: Command already exists: add ! to replace it: %s",name);else semsg(kind==2?e_no_such_user_defined_command_in_current_buffer_str:e_no_such_user_defined_command_str,name);}
'''+tables+'\n'
for name in ['free_ucmd','uc_clear','ex_comclear','get_user_commands','expand_user_command_name','get_user_command_name','get_user_cmd_addr_type','ex_delcommand','uc_add_command']:
 body=original[name][4]
 for old in names:body=re.sub(r'\b'+old+r'\b','reference_'+old,body)
 program+=body+'\n';program+='extern '+re.search(r'extern (.*?);',native[name][3],re.S)[1]+';\n'
program+=r'''
extern size_t reovim_registry_command_layout(size_t *,size_t);
extern size_t reovim_registry_host_layout(size_t *,size_t);
static void layout(void){
 size_t got[21];size_t c[]={sizeof(ucmd_T),_Alignof(ucmd_T),offsetof(ucmd_T,uc_name),offsetof(ucmd_T,uc_argt),offsetof(ucmd_T,uc_rep),offsetof(ucmd_T,uc_def),offsetof(ucmd_T,uc_compl),offsetof(ucmd_T,uc_addr_type),offsetof(ucmd_T,uc_script_ctx),offsetof(ucmd_T,uc_compl_arg),offsetof(ucmd_T,uc_compl_luaref),offsetof(ucmd_T,uc_preview_luaref),offsetof(ucmd_T,uc_luaref)};assert(reovim_registry_command_layout(got,21)==13);assert(memcmp(c,got,sizeof(c))==0);
 size_t h[]={sizeof(ReovimRegistryHost),_Alignof(ReovimRegistryHost),offsetof(ReovimRegistryHost,window_control),offsetof(ReovimRegistryHost,global),offsetof(ReovimRegistryHost,current_buffer),offsetof(ReovimRegistryHost,buffer_commands),offsetof(ReovimRegistryHost,array),offsetof(ReovimRegistryHost,allocation),offsetof(ReovimRegistryHost,attributes),offsetof(ReovimRegistryHost,context),offsetof(ReovimRegistryHost,sourcing_line),offsetof(ReovimRegistryHost,set_context),offsetof(ReovimRegistryHost,lua_free),offsetof(ReovimRegistryHost,no_reference),offsetof(ReovimRegistryHost,buffer_flag),offsetof(ReovimRegistryHost,user),offsetof(ReovimRegistryHost,user_buffer),offsetof(ReovimRegistryHost,command_size),offsetof(ReovimRegistryHost,cpo),offsetof(ReovimRegistryHost,termcodes),offsetof(ReovimRegistryHost,error)};assert(reovim_registry_host_layout(got,21)==21);assert(memcmp(h,got,sizeof(h))==0);
}
static void configure(void){allocation.malloc=allocate;allocation.free=xfree;arrays.alloc=allocate;arrays.realloc=xrealloc;arrays.free=xfree;attributes.addresses=(const ReovimAddressName*)addr_type_complete;attributes.address_count=ARRAY_SIZE(addr_type_complete)-1;options.cmdline_window_type=&command_window_type;commandline.base=&options;windows.current_win=(void**)&current_window;windows.prev_win=(void**)&previous_window;windows.win_buffer=offsetof(win_T,w_buffer);control.windows=&windows;control.commandline=&commandline;host=(ReovimRegistryHost){.window_control=&control,.global=&ucmds,.current_buffer=(void**)&curbuf,.buffer_commands=offsetof(buf_T,b_ucmds),.array=&arrays,.allocation=&allocation,.attributes=&attributes,.context=&current_sctx,.sourcing_line=sourcing_line,.set_context=nlua_set_sctx,.lua_free=api_free_luaref,.no_reference=LUA_NOREF,.buffer_flag=UC_BUFFER,.user=CMD_USER,.user_buffer=CMD_USER_BUF,.command_size=CMD_SIZE,.cpo=(const char**)&p_cpo,.termcodes=replace_termcodes,.error=report_error};}
static void snapshot(garray_T *a){trace("array:%d:%d:%d:%d;",a->ga_len,a->ga_maxlen,a->ga_itemsize,a->ga_growsize);for(int i=0;i<a->ga_len;i++){ucmd_T *c=USER_CMD_GA(a,i);trace("entry:%s:%s:%u:%" PRId64 ":%d:%d:%d:%d:%d:%" PRIu64 ":%s:%d:%d:%d;",c->uc_name,c->uc_rep,c->uc_argt,c->uc_def,c->uc_compl,c->uc_addr_type,c->uc_script_ctx.sc_sid,c->uc_script_ctx.sc_seq,c->uc_script_ctx.sc_lnum,c->uc_script_ctx.sc_chan,c->uc_compl_arg?c->uc_compl_arg:"NULL",c->uc_compl_luaref,c->uc_preview_luaref,c->uc_luaref);}}
static void getter(const char *name){trace("name:%s;",name?name:"NULL");}
static void add(bool rust,const char *name,int mode){char *argument=mode&4?xstrdup("Func"):NULL;int ref=mode&8?44:LUA_NOREF;int result=rust?reovim_uc_add_command(name,strlen(name),"echo test",EX_EXTRA,mode,mode&1?UC_BUFFER:0,EXPAND_NOTHING,argument,ref,ref==LUA_NOREF?LUA_NOREF:ref+1,ADDR_LINES,ref==LUA_NOREF?LUA_NOREF:ref+2,(mode&2)!=0,&host):reference_uc_add_command((char*)name,strlen(name),"echo test",EX_EXTRA,mode,mode&1?UC_BUFFER:0,EXPAND_NOTHING,argument,ref,ref==LUA_NOREF?LUA_NOREF:ref+1,ADDR_LINES,ref==LUA_NOREF?LUA_NOREF:ref+2,(mode&2)!=0);trace("add:%d;",result);snapshot(&ucmds);snapshot(&buffer.b_ucmds);}
static void sequence(bool rust,int mode){
 memset(&buffer,0,sizeof(buffer));memset(&alternate,0,sizeof(alternate));memset(&window,0,sizeof(window));curbuf=&buffer;window.w_buffer=&buffer;ga_init(&ucmds,sizeof(ucmd_T),4);current_sctx=(sctx_T){.sc_sid=33,.sc_seq=1,.sc_lnum=4,.sc_chan=77};logged=0;allocated=freed=0;fallback_termcodes=(mode&16)!=0;
 const char *names[]={"Zeta","Alpha","Middle","Al","Alpha2","Alpha"};
 for(size_t i=0;i<ARRAY_SIZE(names);i++)add(rust,names[i],mode);
 add(rust,"Shared",mode&~1);add(rust,"Shared",mode|1);
 current_sctx.sc_seq++;add(rust,"Alpha",mode);add(rust,"Alpha",mode);current_sctx.sc_sid++;add(rust,"Alpha",mode);
 for(int i=0;i<buffer.b_ucmds.ga_len+ucmds.ga_len+2;i++){getter(rust?reovim_get_user_commands(i,&host):reference_get_user_commands(NULL,i));getter(rust?reovim_expand_user_command_name(i+CMD_SIZE,&host):reference_expand_user_command_name(i+CMD_SIZE));for(int kind=CMD_USER;kind<=CMD_USER_BUF;kind++)getter(rust?reovim_get_user_command_name(i,kind,&host):reference_get_user_command_name(i,kind));}
 window.w_buffer=&alternate;for(int i=0;i<ucmds.ga_len+2;i++)getter(rust?reovim_get_user_commands(i,&host):reference_get_user_commands(NULL,i));window.w_buffer=&buffer;
 for(size_t i=0;i<ARRAY_SIZE(addr_type_complete);i++)getter(rust?reovim_get_user_cmd_addr_type(i,&host):reference_get_user_cmd_addr_type(NULL,i));
 const char *deletions[]={"Missing","Alpha2","-buffer Alpha","-buffer\tZeta","Middle","Alpha","Zeta","Al"};
 for(size_t i=0;i<ARRAY_SIZE(deletions);i++){exarg_T e={.arg=(char*)deletions[i]};if(rust)reovim_ex_delcommand(e.arg,&host);else reference_ex_delcommand(&e);snapshot(&ucmds);snapshot(&buffer.b_ucmds);}
 if(rust)reovim_ex_comclear(&host);else reference_ex_comclear(NULL);snapshot(&ucmds);snapshot(&buffer.b_ucmds);
 curbuf=NULL;if(rust)reovim_ex_comclear(&host);else reference_ex_comclear(NULL);snapshot(&ucmds);assert(allocated==freed);
}

static void large_sequence(bool rust,int count){
 memset(&buffer,0,sizeof(buffer));memset(&window,0,sizeof(window));curbuf=&buffer;window.w_buffer=&buffer;ga_init(&ucmds,sizeof(ucmd_T),4);current_sctx=(sctx_T){.sc_sid=33,.sc_seq=1,.sc_lnum=4,.sc_chan=77};logged=0;allocated=freed=0;fallback_termcodes=false;
 uint32_t random=0x563ac91;
 for(int run=0;run<count+512;run++){
  random=random*1664525+1013904223;int index=run<count?count-run-1:(int)(random%(count+128));char name[32];snprintf(name,32,"Cmd%05d",index);bool force=run<count||(random&1)!=0;int result=rust?reovim_uc_add_command(name,strlen(name),"echo test",EX_EXTRA,run,0,EXPAND_NOTHING,NULL,LUA_NOREF,LUA_NOREF,ADDR_LINES,LUA_NOREF,force,&host):reference_uc_add_command(name,strlen(name),"echo test",EX_EXTRA,run,0,EXPAND_NOTHING,NULL,LUA_NOREF,LUA_NOREF,ADDR_LINES,LUA_NOREF,force);trace("result:%d;",result);
 }
 snapshot(&ucmds);
 if(rust)reovim_ex_comclear(&host);else reference_ex_comclear(NULL);assert(allocated==freed);
}
int main(void){configure();layout();static char reference[1048576];for(int mode=0;mode<32;mode++){sequence(false,mode);strcpy(reference,log_buffer);sequence(true,mode);assert(strcmp(reference,log_buffer)==0);}for(int count=257;count<=1024;count+=767){large_sequence(false,count);strcpy(reference,log_buffer);large_sequence(true,count);assert(strcmp(reference,log_buffer)==0);}puts("34 original registry scenarios,34 ABI values,9 exact fallbacks passed");}
'''
(out/'verify.c').write_text(program)
includes=['-I/opt/homebrew/include']+['-I'+str(root/p)for p in ['build/reovim/src/nvim/auto','upstream/neovim/src','tests/retired_headers','build/reovim/include','build/reovim/cmake.config']]
archive=root/'build/reovim/rust/release/libreovim_core.a'
archives={'final':archive}
initial=root/'build/user-registry-preopt/target/release/libreovim_core.a'
if initial.exists():archives['initial']=initial
for name,current in archives.items():
 subprocess.run(['cc','-std=gnu11','-O2','-fsanitize=address,undefined',*includes,str(out/'verify.c'),str(current),'-Wl,-dead_strip','-o',str(out/('verify-'+name))],check=True)
 subprocess.run([str(out/('verify-'+name))],check=True)
