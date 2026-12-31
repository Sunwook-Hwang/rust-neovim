# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare exact user-command lookup/context bodies and Native storage side effects."""
from pathlib import Path
import re,subprocess
from foundations_native import functions,original_source
root=Path(__file__).resolve().parents[1];out=root/'build/user-context-verify';out.mkdir(exist_ok=True)
ref=original_source();original=functions(ref/'usercmd.c');native=functions(root/'upstream/neovim/src/nvim/usercmd.c');names=['find_ucmd','set_context_in_user_cmd','set_context_in_user_cmdarg']
for name in names:assert native[name][3].split('\n#else\n',1)[1].rsplit('\n#endif\n',1)[0].strip()==original[name][3].strip(),name
program=r'''
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <utf8proc.h>
#include "auto/config.h"
#include "nvim/ascii_defs.h"
#include "nvim/buffer_defs.h"
#include "nvim/usercmd.h"
#include "nvim/window.h"
#include "nvim/reovim_user_command_defs.h"
#include "nvim/reovim_window_control_defs.h"
#define STRNICMP strncasecmp
#define ucmds fixture_commands
#define prevwin_curwin controlled_prevwin
#define MB_PTR_ADV(p) (p += utfc_ptr2len(p))
#define utf_ptr2char reference_utf_ptr2char
#define utf_ptr2len reference_utf_ptr2len
#define utf_iscomposing reference_utf_iscomposing
#define utf_composinglike reference_utf_composinglike
#define utfc_ptr2len reference_utfc_ptr2len
#define arabic_maycombine reference_arabic_maycombine
#define arabic_combine reference_arabic_combine
typedef utf8proc_int32_t GraphemeState;
#define GRAPHEME_STATE_INIT 0
static bool p_arshape=true,p_tbidi=false;
static const char *skipwhite(const char *p){while(ascii_iswhite(*p))p++;return p;}
static const char *skiptowhite(const char *p){while(*p&&!ascii_iswhite(*p))p++;return p;}
static buf_T buffer;
static win_T window;
static garray_T ucmds;
static win_T *prevwin_curwin(void){return &window;}
static int sourcing_line(void){return 17;}
#define SOURCING_LNUM sourcing_line()
static int dispatch;
static const char *set_context_in_menu_cmd(expand_T *xp,const char *cmd,char *arg,bool force){dispatch=1+force;xp->xp_context=73;xp->xp_arg=(char*)cmd;return arg+(*arg!=0);}
static const char *set_context_in_map_cmd(expand_T *xp,const char *cmd,char *arg,bool force,bool a,bool b,cmdidx_T index){assert(!a&&!b&&index==CMD_map&&strcmp(cmd,"map")==0);dispatch=3+force;xp->xp_context=74;return arg;}
static const char *menu(void *xp,const char *cmd,const char *arg,bool force){return set_context_in_menu_cmd(xp,cmd,(char*)arg,force);}
static const char *mapping(void *xp,const char *arg,bool force){return set_context_in_map_cmd(xp,"map",(char*)arg,force,false,false,CMD_map);}
static win_T *current_window=&window,*previous_window;static int command_window_type;
static ReovimOptionHost options={.cmdline_window_type=&command_window_type};static ReovimCommandBoundaryHost commandline={.base=&options};static ReovimWindowHost windows={.current_win=(void**)&current_window,.prev_win=(void**)&previous_window,.win_buffer=offsetof(win_T,w_buffer)};static ReovimWindowControlHost control={.windows=&windows,.commandline=&commandline};
static ReovimUserCommandHost user={.nothing=EXPAND_NOTHING};
static ReovimAttributeHost attributes={.user=&user,.compare=strncasecmp};
static ReovimRegistryHost registry={.window_control=&control,.global=&ucmds,.buffer_commands=offsetof(buf_T,b_ucmds),.attributes=&attributes,.sourcing_line=sourcing_line,.user=CMD_USER,.user_buffer=CMD_USER_BUF};
static ReovimUserContextHost host={.registry=&registry,.command=offsetof(exarg_T,cmd),.command_index=offsetof(exarg_T,cmdidx),.flags=offsetof(exarg_T,argt),.user_index=offsetof(exarg_T,useridx),.address=offsetof(exarg_T,addr_type),.expand_context=offsetof(expand_T,xp_context),.pattern=offsetof(expand_T,xp_pattern),.lua_reference=offsetof(expand_T,xp_luaref),.argument=offsetof(expand_T,xp_arg),.script_context=offsetof(expand_T,xp_script_ctx),.contexts={EXPAND_UNSUCCESSFUL,EXPAND_USER_CMD_FLAGS,EXPAND_USER_COMPLETE,EXPAND_USER_NARGS,EXPAND_USER_ADDR_TYPE,EXPAND_USER_COMMANDS,EXPAND_MENUS,EXPAND_COMMANDS,EXPAND_MAPPINGS},.file_flag=EX_XFILE,.menu=menu,.mapping=mapping};
'''
mb=(ref/'mbyte.c').read_text();ar=(ref/'arabic.c').read_text()
a=mb.index('const uint8_t utf8len_tab[]');program+=mb[a:mb.index('\n};',a)+3]+'\n'
a=ar.index('enum {');program+=ar[a:ar.index('\n};',a)+3]+'\n'
for name in ['arabic_maycombine','arabic_combine']:program+=functions(ref/'arabic.c')[name][4]+'\n'
for name in ['utf_ptr2char','utf_ptr2len','utf_iscomposing','utf_composinglike','utfc_ptr2len']:program+=functions(ref/'mbyte.c')[name][4]+'\n'
for name in names:
 body=original[name][4]
 for old in names:body=re.sub(r'\b'+old+r'\b','reference_'+old,body)
 program+=body+'\n';program+='extern '+re.search(r'extern (.*?);',native[name][3],re.S)[1]+';\n'
program+=r'''
extern size_t reovim_user_context_host_layout(size_t *,size_t);
static void layout(void){size_t got[18];size_t expected[]={sizeof(ReovimUserContextHost),_Alignof(ReovimUserContextHost),offsetof(ReovimUserContextHost,registry),offsetof(ReovimUserContextHost,command),offsetof(ReovimUserContextHost,command_index),offsetof(ReovimUserContextHost,flags),offsetof(ReovimUserContextHost,user_index),offsetof(ReovimUserContextHost,address),offsetof(ReovimUserContextHost,expand_context),offsetof(ReovimUserContextHost,pattern),offsetof(ReovimUserContextHost,lua_reference),offsetof(ReovimUserContextHost,argument),offsetof(ReovimUserContextHost,script_context),offsetof(ReovimUserContextHost,contexts),offsetof(ReovimUserContextHost,file_flag),offsetof(ReovimUserContextHost,menu),offsetof(ReovimUserContextHost,mapping),offsetof(ReovimUserContextHost,cluster_length)};assert(reovim_user_context_host_layout(got,18)==18);assert(memcmp(got,expected,sizeof(expected))==0);}
static size_t cases;
static void lookup(char *input,int length,int optional){
 exarg_T c={.cmd=input,.cmdidx=CMD_SIZE,.argt=71,.useridx=42,.addr_type=ADDR_NONE},r=c;expand_T cx={.xp_context=87,.xp_luaref=-17,.xp_arg="sentinel",.xp_script_ctx={.sc_sid=41,.sc_seq=42,.sc_lnum=43,.sc_chan=44}},rx=cx;int cf=9,rf=9,cc=8,rc=8;
 char *a=reference_find_ucmd(&c,input+length,optional&1?&cf:NULL,optional&2?&cx:NULL,optional&4?&cc:NULL);
 char *b=reovim_find_ucmd(&r,input+length,optional&1?&rf:NULL,optional&2?&rx:NULL,optional&4?&rc:NULL,&host);
 assert(a==b&&memcmp(&c,&r,sizeof(c))==0&&memcmp(&cx,&rx,sizeof(cx))==0&&cf==rf&&cc==rc);cases++;
}
static void attribute(const char *input){expand_T c={.xp_context=87,.xp_pattern="sentinel"},r=c;assert(reference_set_context_in_user_cmd(&c,input)==reovim_set_context_in_user_cmd(&r,input,&host));assert(memcmp(&c,&r,sizeof(c))==0);cases++;}
static void argument(const char *input,int context,int flags,bool force){expand_T c={.xp_context=87,.xp_pattern="sentinel"},r=c;dispatch=0;const char *a=reference_set_context_in_user_cmdarg("Cmd",input,flags,context,&c,force);int cd=dispatch;dispatch=0;const char *b=reovim_set_context_in_user_cmdarg("Cmd",input,flags,context,&r,force,&host);assert(a==b&&memcmp(&c,&r,sizeof(c))==0&&dispatch==cd);cases++;}
int main(void){layout();host.cluster_length=utfc_ptr2len;window.w_buffer=&buffer;
 const char *all[]={"Al","Alpha","Alpha2","Alpha20","Beta","Betamax","Cmd","Zeta"};ucmd_T globals[8],locals[8];
 for(int mode=0;mode<256;mode++){
  int gn=0,ln=0;
  for(int i=0;i<8;i++){
   ucmd_T entry={.uc_name=(char*)all[i],.uc_argt=(uint32_t)(i+1),.uc_compl=i,.uc_addr_type=ADDR_LINES,.uc_compl_arg=(char*)all[7-i],.uc_compl_luaref=i+17,.uc_script_ctx={.sc_sid=i,.sc_seq=i+1,.sc_lnum=i+2,.sc_chan=i+3}};
   if(mode&(1<<i))globals[gn++]=entry;
   if(((unsigned)mode*37u+13u)&(1<<i)){entry.uc_argt+=100;locals[ln++]=entry;}
  }
  ucmds=(garray_T){.ga_len=gn,.ga_data=globals};buffer.b_ucmds=(garray_T){.ga_len=ln,.ga_data=locals};
  const char *inputs[]={"","A","Al","Alpha","Alpha2","Alpha20","Alpha200","Al17","Beta","Bet","Betamax","Cmd3","Zeta","Unknown","Xl","Blpha","AlphaX","Alpha2X"};
  for(size_t i=0;i<ARRAY_SIZE(inputs);i++)for(size_t len=0;len<=strlen(inputs[i]);len++)for(int optional=0;optional<8;optional++)lookup((char*)inputs[i],len,optional);
 }
 const char *attrs[]={"","-","-n","-nargs=","-nargs=*","-complete=","-COMPLETE=f","-addr=","-=","-c=foo","-x=","-complete=file -nargs=* Name echo hi","-nargs=*\tName\techo hi","Name","Name ","Name echo hi","-bang Name","-complete=file  ","-addr=lines\t","--=x"};
 for(size_t i=0;i<ARRAY_SIZE(attrs);i++)attribute(attrs[i]);
 const char *args[]={""," ","foo bar","foo\\ bar baz","foo\\\\ bar","foo\\","a\tb","e\xcc\x81 space","\xd9\x84\xd8\xa7 foo","\xf0\x9f\x98\x80 foo","\x80 space","\xf8\x88\x80\x80\x80 foo","foo\\\xcc\x81 bar","foo \\ bar","a  b "};
 int contexts[]={EXPAND_NOTHING,EXPAND_MENUS,EXPAND_COMMANDS,EXPAND_MAPPINGS,EXPAND_USER_DEFINED,EXPAND_USER_LUA,EXPAND_USER_LIST,EXPAND_BUFFERS};
 for(size_t i=0;i<ARRAY_SIZE(args);i++)for(size_t j=0;j<ARRAY_SIZE(contexts);j++)for(int mode=0;mode<4;mode++)argument(args[i],contexts[j],mode&1?EX_XFILE:0,(mode&2)!=0);
 printf("%zu original C/Rust lookup and context cases,18 ABI values,3 exact fallbacks passed\n",cases);
}
'''
(out/'verify.c').write_text(program)
includes=['-I/opt/homebrew/include']+['-I'+str(root/p)for p in ['build/reovim/src/nvim/auto','upstream/neovim/src','tests/retired_headers','build/reovim/include','build/reovim/cmake.config']]
archives={'final':root/'build/reovim/rust/release/libreovim_core.a'}
initial=root/'build/user-context-preopt/target/release/libreovim_core.a'
if initial.exists():archives['initial']=initial
for name,archive in archives.items():
 subprocess.run(['cc','-std=gnu11','-O2','-fsanitize=address,undefined',*includes,str(out/'verify.c'),str(archive),'-L/opt/homebrew/lib','-lutf8proc','-Wl,-dead_strip','-o',str(out/('verify-'+name))],check=True)
 subprocess.run([str(out/('verify-'+name))],check=True)
