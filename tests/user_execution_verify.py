# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Original execution controller and token kernels versus Rust, with reentrant services."""
from pathlib import Path
import re,subprocess
from foundations_native import functions,original_source
root=Path(__file__).resolve().parents[1];out=root/'build/user-execution-verify';out.mkdir(exist_ok=True)
ref=original_source();original=functions(ref/'usercmd.c');native=functions(root/'upstream/neovim/src/nvim/usercmd.c')
assert native['do_ucmd'][3].split('\n#else\n',1)[1].rsplit('\n#endif\n',1)[0].strip()==original['do_ucmd'][3].strip()
s=(root/'tests/user_expansion_verify.py').read_text();prefix=s[:s.index("(out/'verify.c').write_text(program)")];scope={'__file__':str(root/'tests/user_expansion_verify.py')};exec(compile(prefix,str(root/'tests/user_expansion_verify.py'),'exec'),scope);program=scope['program'];program=program[:program.index('int main(void)')]
program+=r'''
#include "nvim/buffer_defs.h"
#include "nvim/keycodes.h"
#include "nvim/ex_docmd.h"
#include "nvim/reovim_window_control_defs.h"
#define ucmds fixture_commands
#define prevwin_curwin controlled_prevwin
#define current_sctx controlled_context
#define do_cmdline controlled_commandline
#define nlua_do_ucmd controlled_lua
#define uc_check_code reference_uc_check_code
#define xfree release
static garray_T ucmds;
static buf_T buffer;
static win_T window;
static sctx_T current_sctx;
static ReovimAllocationHost allocation;
static ReovimRegistryHost registry;
static ReovimExecutionHost execution;
static char result_text[16384];
static int command_calls,lua_calls,result_flags,result_sid,result_preview,result_reference;
static win_T *prevwin_curwin(void){return &window;}
static win_T *current_window=&window,*previous_window;static int command_window_type;
static ReovimOptionHost options={.cmdline_window_type=&command_window_type};static ReovimCommandBoundaryHost commandline={.base=&options};static ReovimWindowControlHost control={.windows=&windows,.commandline=&commandline};
static garray_T *active;
static void invalidate(void){ucmd_T *c=active->ga_data;release(c->uc_rep);release((char*)c);active->ga_data=NULL;active->ga_len=0;current_sctx=(sctx_T){.sc_sid=999,.sc_seq=998,.sc_lnum=997,.sc_chan=996};}
static char *controlled_getline(int c,void *cookie,int indent,bool do_concat){(void)c;(void)cookie;(void)indent;(void)do_concat;return NULL;}
static void do_cmdline(char *text,LineGetter fn,void *cookie,int flags){assert(fn==controlled_getline&&cookie==&buffer);command_calls++;assert(strlen(text)<sizeof(result_text));strcpy(result_text,text);result_flags=flags;result_sid=current_sctx.sc_sid;invalidate();}
static int nlua_do_ucmd(ucmd_T *cmd,exarg_T *eap,bool preview){assert(eap->cookie==&buffer);lua_calls++;result_sid=current_sctx.sc_sid;result_preview=preview;result_reference=preview?cmd->uc_preview_luaref:cmd->uc_luaref;invalidate();return 77;}
static int lua(ucmd_T *cmd,void *eap,bool preview){return nlua_do_ucmd(cmd,eap,preview);}
static void execute(char *text,void *arg,int flags){exarg_T *eap=arg;do_cmdline(text,eap->ea_getline,eap->cookie,flags);}
'''
program+=re.sub(r'\bdo_ucmd\b','reference_do_ucmd',original['do_ucmd'][4])+'\n'
program+='extern '+re.search(r'extern (.*?);',native['do_ucmd'][3],re.S)[1]+';\n'
program+=r'''
extern size_t reovim_execution_host_layout(size_t *,size_t);
static void execution_layout(void){size_t got[11],expected[]={sizeof(ReovimExecutionHost),_Alignof(ReovimExecutionHost),offsetof(ReovimExecutionHost,registry),offsetof(ReovimExecutionHost,expansion),offsetof(ReovimExecutionHost,offsets),offsetof(ReovimExecutionHost,modifiers),offsetof(ReovimExecutionHost,modifier_offsets),offsetof(ReovimExecutionHost,special),offsetof(ReovimExecutionHost,command_flags),offsetof(ReovimExecutionHost,lua),offsetof(ReovimExecutionHost,execute)};assert(reovim_execution_host_layout(got,11)==11);assert(memcmp(got,expected,sizeof(expected))==0);}
static void setup_execution(void){configure();allocation.malloc=allocate;allocation.free=(void(*)(void*))release;windows.current_win=(void**)&current_window;windows.prev_win=(void**)&previous_window;windows.win_buffer=offsetof(win_T,w_buffer);registry=(ReovimRegistryHost){.window_control=&control,.global=&ucmds,.buffer_commands=offsetof(buf_T,b_ucmds),.attributes=&attributes,.allocation=&allocation,.context=&current_sctx,.user=CMD_USER};execution=(ReovimExecutionHost){.registry=&registry,.expansion=&host,.offsets={offsetof(exarg_T,cmdidx),offsetof(exarg_T,useridx),offsetof(exarg_T,arg),offsetof(exarg_T,args),offsetof(exarg_T,arglens),offsetof(exarg_T,argc),offsetof(exarg_T,line1),offsetof(exarg_T,line2),offsetof(exarg_T,addr_count),offsetof(exarg_T,regname),offsetof(exarg_T,forceit),offsetof(exarg_T,argt)},.modifiers=&cmdmod,.modifier_offsets={offsetof(cmdmod_T,cmod_flags),offsetof(cmdmod_T,cmod_split),offsetof(cmdmod_T,cmod_tab),offsetof(cmdmod_T,cmod_verbose)},.special={K_SPECIAL,KS_SPECIAL,KE_FILLER},.command_flags=DOCMD_VERBOSE|DOCMD_NOWAIT|DOCMD_KEYTYPED,.lua=lua,.execute=execute};attributes.masks[2]=EX_KEEPSCRIPT;attributes.masks[5]=EX_NOSPC;window.w_buffer=&buffer;}
struct snapshot { char text[16384];sctx_T context;int command_calls,lua_calls,flags,sid,preview,reference,result;size_t allocated,freed; };
static struct snapshot run(bool rust,const char *replacement,const char *argument,int mode,bool preview){allocated=freed=0;command_calls=lua_calls=result_flags=result_sid=result_preview=result_reference=0;memset(result_text,0,sizeof(result_text));current_sctx=(sctx_T){.sc_sid=41,.sc_seq=42,.sc_lnum=43,.sc_chan=44};cmdmod=(cmdmod_T){.cmod_flags=CMOD_SILENT|CMOD_KEEPJUMPS,.cmod_split=WSP_VERT,.cmod_tab=2,.cmod_verbose=3};
 ucmd_T *cmd=allocate(sizeof(*cmd));memset(cmd,0,sizeof(*cmd));cmd->uc_rep=allocate(strlen(replacement)+1);strcpy(cmd->uc_rep,replacement);cmd->uc_def=17;cmd->uc_argt=mode&4?EX_KEEPSCRIPT:0;cmd->uc_script_ctx.sc_sid=73;cmd->uc_luaref=mode&16?23:-2;cmd->uc_preview_luaref=31;ucmds=(garray_T){.ga_len=1,.ga_data=cmd};buffer.b_ucmds=(garray_T){.ga_len=1,.ga_data=cmd};active=mode&8?&buffer.b_ucmds:&ucmds;
 char *args[]={"one space","e\xcc\x81","\\quote\""};size_t lengths[]={9,3,7};exarg_T e={.arg=(char*)argument,.args=mode&8?args:NULL,.arglens=lengths,.argc=3,.argt=mode&1?EX_NOSPC:0,.forceit=mode&2?7:0,.cmdidx=mode&8?CMD_USER_BUF:CMD_USER,.useridx=0,.line1=3,.line2=11,.addr_count=2,.regname='a',.ea_getline=controlled_getline,.cookie=&buffer};
 int result=rust?reovim_do_ucmd(&e,preview,&execution):reference_do_ucmd(&e,preview);
 struct snapshot value={0};memcpy(value.text,result_text,sizeof(result_text));value.context=current_sctx;value.command_calls=command_calls;value.lua_calls=lua_calls;value.flags=result_flags;value.sid=result_sid;value.preview=result_preview;value.reference=result_reference;value.result=result;value.allocated=allocated;value.freed=freed;assert(allocated==freed);return value;
}
int main(void){setup_execution();execution_layout();size_t cases=0;const char *replacements[]={"","echo plain","<args>","<q-args>","<f-args>","<q-args>|<f-args>|<args>","<bang> <line1> <line2> <range> <count> <reg> <mods>","<lt><unknown><broken","abc<unknown>def","<ARGS>","<q-lt>","\x80\xfeX<args>","before\x80\xfeXafter","<args>\x80\xfeX","\x80\xfeX<q-args>\x80\xfeX","\x80\x01X<args>","aaaaaaaaaaaaaaa","aaaaaaaaaaaaaaaa","aaaaaaaaaaaaaaaaa","aaaaaaaaaaaaaaa\x80\xfeX<args>","aaaaaaaaaaaaaaaa\x80\xfeX<args>","aaaaaaaaaaaaaaaaa\x80\xfeX<args>","aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa<q-args>","aaaaaaaaaaaaaaaae\xcc\x81<args>"};const char *arguments[]={"","foo bar","foo\\ bar baz","e\xcc\x81 foo","한글 two","\xd9\x84\xd8\xa7 foo","\\quote\"","a\tb"};
 for(size_t r=0;r<ARRAY_SIZE(replacements);r++)for(size_t a=0;a<ARRAY_SIZE(arguments);a++)for(int mode=0;mode<32;mode++){struct snapshot c=run(false,replacements[r],arguments[a],mode,false),rust=run(true,replacements[r],arguments[a],mode,false);if(memcmp(&c,&rust,sizeof(c))!=0){fprintf(stderr,"mismatch mode=%d r=%zu a=%zu C=%s R=%s alloc=%zu/%zu freed=%zu/%zu sid=%d/%d result=%d/%d\n",mode,r,a,c.text,rust.text,c.allocated,rust.allocated,c.freed,rust.freed,c.sid,rust.sid,c.result,rust.result);for(size_t i=0;i<sizeof(c);i++)if(((unsigned char*)&c)[i]!=((unsigned char*)&rust)[i])fprintf(stderr,"byte %zu:%d/%d\n",i,((unsigned char*)&c)[i],((unsigned char*)&rust)[i]);abort();}cases++;}
 for(int mode=0;mode<32;mode++){struct snapshot c=run(false,"preview","",mode,true),rust=run(true,"preview","",mode,true);assert(memcmp(&c,&rust,sizeof(c))==0);cases++;}
 printf("%zu original execution/token cases,11 ABI values,1 exact fallback passed with command-storage invalidation\n",cases);}
'''
(out/'verify.c').write_text(program)
includes=['-I/opt/homebrew/include']+['-I'+str(root/p)for p in ['build/reovim/src/nvim/auto','upstream/neovim/src','tests/retired_headers','build/reovim/include','build/reovim/cmake.config']]
archives={'final':root/'build/reovim/rust/release/libreovim_core.a'}
initial=root/'build/user-execution-preopt/target/release/libreovim_core.a'
if initial.exists():archives['initial']=initial
for name,archive in archives.items():
 subprocess.run(['cc','-std=gnu11','-O2','-fsanitize=address,undefined',*includes,str(out/'verify.c'),str(archive),'-L/opt/homebrew/lib','-lutf8proc','-Wl,-dead_strip','-o',str(out/('verify-'+name))],check=True)
 subprocess.run([str(out/('verify-'+name))],check=True)
