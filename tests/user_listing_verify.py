# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare exact list output events, filtering and interruption boundaries."""
from pathlib import Path
import re,subprocess
from foundations_native import functions,original_source
root=Path(__file__).resolve().parents[1];out=root/'build/user-listing-verify';out.mkdir(exist_ok=True)
ref=original_source();original=functions(ref/'usercmd.c');native=functions(root/'upstream/neovim/src/nvim/usercmd.c')
assert native['uc_list'][3].split('\n#else\n',1)[1].rsplit('\n#endif\n',1)[0].strip()==original['uc_list'][3].strip()
s=(ref/'usercmd.c').read_text();tables=''
for marker in ['static const char *command_complete[]','static struct {\n  cmd_addr_T expand;']:
 a=s.index(marker);tables+=s[a:s.index('};',a)+2]+'\n'
program=r'''
#include <assert.h>
#include <inttypes.h>
#include <luajit-2.1/lauxlib.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "auto/config.h"
#include "nvim/buffer_defs.h"
#include "nvim/ascii_defs.h"
#include "nvim/usercmd.h"
#include "nvim/window.h"
#include "nvim/highlight_defs.h"
#include "nvim/reovim_user_command_defs.h"
#include "nvim/reovim_window_control_defs.h"
#define _(s) (s)
#define IOSIZE 1025
#define ucmds fixture_commands
#define prevwin_curwin controlled_prevwin
#define last_set_msg controlled_last_set_msg
static garray_T ucmds;
static buf_T buffer;
static win_T window;
static char IObuff[IOSIZE];
static bool got_int;
static int Columns=80;
static OptInt p_verbose;
static int filter_mode,events,interrupt_at,allocated,freed;
static char log_buffer[32768];static size_t logged;
static void trace(const char *format,...){va_list ap;va_start(ap,format);logged+=vsnprintf(log_buffer+logged,sizeof(log_buffer)-logged,format,ap);va_end(ap);assert(logged<sizeof(log_buffer));events++;if(interrupt_at&&events==interrupt_at)got_int=true;}
static win_T *prevwin_curwin(void){return &window;}
static win_T *current_window=&window,*previous_window;static int command_window_type;
static ReovimOptionHost options={.cmdline_window_type=&command_window_type};static ReovimCommandBoundaryHost commandline={.base=&options};static ReovimWindowHost windows={.current_win=(void**)&current_window,.prev_win=(void**)&previous_window,.win_buffer=offsetof(win_T,w_buffer)};static ReovimWindowControlHost control={.windows=&windows,.commandline=&commandline};
static void msg_ext_set_kind(const char *kind){trace("kind:%s;",kind);}
static bool message_filtered(const char *name){trace("filter:%s;",name);return filter_mode==1||(filter_mode==2&&name[0]=='B');}
static void msg_puts_title(const char *title){trace("title:%s;",title);}
static void msg_putchar(int c){trace("char:%d;",c);}
static void msg_puts(const char *s){trace("put:%s;",s);}
static int msg_outtrans(const char *s,int hl,bool hist){trace("trans:%d:%d:%s;",hl,hist,s);return 0;}
static void msg_puts_hl(const char *s,int hl,bool hist){trace("hl:%d:%d:%s;",hl,hist,s);}
static char *nlua_funcref_str(LuaRef ref,Arena *arena){assert(!arena);trace("ref:%d;",ref);char *p=malloc(32);allocated++;snprintf(p,32,"function-%d",ref);return p;}
static void release(void *p){trace("free:%d;",p!=NULL);if(p){freed++;free(p);}}
#define xfree release
static int msg_outtrans_special(const char *s,bool from,int width){trace("special:%d:%d:%s;",from,width,s);return 0;}
static void last_set_msg(sctx_T context){trace("context:%d:%d:%d:%" PRIu64 ";",context.sc_sid,context.sc_seq,context.sc_lnum,context.sc_chan);}
static void line_breakcheck(void){trace("break;");}
static void msg(const char *text,int hl){trace("none:%d:%s;",hl,text);}
static void title(void){msg_puts_title("\n    Name              Args Address Complete    Definition");}
static void none(void){msg("No user-defined commands found",0);}
static size_t number(char *p,size_t n,int64_t value,bool count){int wrote=snprintf(p,n,count?"%" PRId64 "c":"%" PRId64,value);assert(wrote>0);return (size_t)wrote;}
static size_t text(char *p,size_t n,const char *s){int wrote=snprintf(p,n,"%s",s);assert(wrote>0);return (size_t)wrote;}
'''+tables+r'''
static char *get_command_complete(int index){return index<0||(size_t)index>=ARRAY_SIZE(command_complete)?NULL:(char*)command_complete[index];}
static ReovimUserCommandHost user={.completions=command_complete,.completion_count=ARRAY_SIZE(command_complete)};
static ReovimAttributeHost attributes={.user=&user,.addresses=(const ReovimAddressName*)addr_type_complete,.address_count=ARRAY_SIZE(addr_type_complete)-1,.masks={EX_BANG,EX_REGSTR,EX_KEEPSCRIPT,EX_TRLBAR,EX_EXTRA,EX_NOSPC,EX_NEEDARG,EX_RANGE,EX_DFLALL,EX_ZEROR,EX_COUNT,EX_BUFNAME,EX_XFILE},.contexts={ADDR_NONE,ADDR_LINES}};
static ReovimAllocationHost allocation={.free=release};
static ReovimRegistryHost registry={.window_control=&control,.global=&ucmds,.buffer_commands=offsetof(buf_T,b_ucmds),.attributes=&attributes,.allocation=&allocation,.no_reference=LUA_NOREF};
static ReovimListingHost host={.registry=&registry,.buffer=IObuff,.capacity=IOSIZE,.interrupt=&got_int,.columns=&Columns,.verbose=&p_verbose,.name_highlight=HLF_D,.lua_highlight=HLF_8,.kind=msg_ext_set_kind,.filter=message_filtered,.title=title,.character=msg_putchar,.put=msg_puts,.translate=msg_outtrans,.highlight=msg_puts_hl,.reference=nlua_funcref_str,.special=msg_outtrans_special,.last_set=last_set_msg,.break_check=line_breakcheck,.none=none,.number=number,.text=text};
'''
program+=re.sub(r'\buc_list\b','reference_uc_list',original['uc_list'][4])+'\n';program+='extern '+re.search(r'extern (.*?);',native['uc_list'][3],re.S)[1]+';\n'
program+=r'''
extern size_t reovim_listing_host_layout(size_t *,size_t);
static void layout(void){size_t got[24],expected[]={sizeof(ReovimListingHost),_Alignof(ReovimListingHost),offsetof(ReovimListingHost,registry),offsetof(ReovimListingHost,buffer),offsetof(ReovimListingHost,capacity),offsetof(ReovimListingHost,interrupt),offsetof(ReovimListingHost,columns),offsetof(ReovimListingHost,verbose),offsetof(ReovimListingHost,name_highlight),offsetof(ReovimListingHost,lua_highlight),offsetof(ReovimListingHost,kind),offsetof(ReovimListingHost,filter),offsetof(ReovimListingHost,title),offsetof(ReovimListingHost,character),offsetof(ReovimListingHost,put),offsetof(ReovimListingHost,translate),offsetof(ReovimListingHost,highlight),offsetof(ReovimListingHost,reference),offsetof(ReovimListingHost,special),offsetof(ReovimListingHost,last_set),offsetof(ReovimListingHost,break_check),offsetof(ReovimListingHost,none),offsetof(ReovimListingHost,number),offsetof(ReovimListingHost,text)};assert(reovim_listing_host_layout(got,24)==24);assert(memcmp(got,expected,sizeof(expected))==0);}
static void reset(int interrupt){got_int=false;events=allocated=freed=0;logged=0;memset(log_buffer,0,sizeof(log_buffer));memset(IObuff,0x73,sizeof(IObuff));interrupt_at=interrupt;}
static void compare(const char *prefix,size_t length,int mode,int64_t def,int filter,int stop,int settings){ucmd_T commands[4];memset(commands,0,sizeof(commands));const char *names[]={"Alpha","Beta123456789012345678901234567890","Bravo","Zeta"};for(int i=0;i<4;i++){commands[i]=(ucmd_T){.uc_name=(char*)names[i],.uc_rep=settings&1?"":"echo e\xcc\x81 한글",.uc_def=def,.uc_argt=(uint32_t)mode,.uc_compl=mode%((int)ARRAY_SIZE(command_complete)+2)-1,.uc_addr_type=addr_type_complete[mode%ARRAY_SIZE(addr_type_complete)].expand,.uc_luaref=settings&2?37:LUA_NOREF,.uc_script_ctx={.sc_sid=i+17,.sc_seq=3,.sc_lnum=4,.sc_chan=5}};}
 buffer.b_ucmds=(garray_T){.ga_len=settings&32?0:1+(settings%2),.ga_data=commands};ucmds=(garray_T){.ga_len=settings&32?0:settings&16?0:2,.ga_data=commands+1};window.w_buffer=&buffer;p_verbose=settings&4?7:0;Columns=settings&8?40:80;filter_mode=filter;char expected[32768],expected_io[IOSIZE];reset(stop);reference_uc_list((char*)prefix,length);strcpy(expected,log_buffer);memcpy(expected_io,IObuff,IOSIZE);bool interrupted=got_int;assert(allocated==freed);reset(stop);reovim_uc_list((char*)prefix,length,&host);assert(strcmp(expected,log_buffer)==0&&memcmp(expected_io,IObuff,IOSIZE)==0&&interrupted==got_int&&allocated==freed);}
int main(void){layout();size_t cases=0;const char *prefixes[]={"","A","B","Beta","Z","Unknown"};int masks[]={EX_BANG,EX_REGSTR,EX_TRLBAR,EX_EXTRA,EX_NOSPC,EX_NEEDARG,EX_RANGE,EX_DFLALL,EX_COUNT};int64_t defaults[]={INT64_MIN,-1,0,17,INT64_MAX};for(int flags=0;flags<512;flags++){int mode=0;for(int i=0;i<9;i++)if(flags&(1<<i))mode|=masks[i];for(size_t d=0;d<ARRAY_SIZE(defaults);d++){compare(prefixes[flags%6],strlen(prefixes[flags%6]),mode,defaults[d],flags%3,flags%31,flags%16);cases++;}}
 for(int mode=0;mode<32;mode++)for(int stop=0;stop<48;stop++){compare("",0,EX_EXTRA|EX_COUNT,17,mode%3,stop,mode);cases++;}
 compare("",0,0,0,0,0,32);cases++;printf("%zu original listing/event cases,24 ABI values,1 exact fallback passed\n",cases);}
'''
(out/'verify.c').write_text(program)
includes=['-I/opt/homebrew/include']+['-I'+str(root/p)for p in ['build/reovim/src/nvim/auto','upstream/neovim/src','tests/retired_headers','build/reovim/include','build/reovim/cmake.config']]
archives={'final':root/'build/reovim/rust/release/libreovim_core.a'}
initial=root/'build/user-listing-preopt/target/release/libreovim_core.a'
if initial.exists():archives['initial']=initial
for name,archive in archives.items():
 subprocess.run(['cc','-std=gnu11','-O2','-fsanitize=address,undefined',*includes,str(out/'verify.c'),str(archive),'-Wl,-dead_strip','-o',str(out/('verify-'+name))],check=True)
 subprocess.run([str(out/('verify-'+name))],check=True)
