# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare original split quoting/token controllers, Unicode traversal, caches and output bytes."""
from pathlib import Path
import re,subprocess,json
from foundations_native import functions,original_source
root=Path(__file__).resolve().parents[1];out=root/'build/user-expansion-verify';out.mkdir(exist_ok=True)
ref=original_source();original=functions(ref/'usercmd.c');native=functions(root/'upstream/neovim/src/nvim/usercmd.c');names=['uc_split_args','uc_check_code']
for name in names:assert native[name][3].split('\n#else\n',1)[1].rsplit('\n#endif\n',1)[0].strip()==original[name][3].strip(),name
mb=(ref/'mbyte.c').read_text();ar=(ref/'arabic.c').read_text()
program=r'''
#include <assert.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <utf8proc.h>
#include "auto/config.h"
#include "nvim/ascii_defs.h"
#include "nvim/usercmd.h"
#include "nvim/window.h"
#include "nvim/reovim_user_command_defs.h"
#define STRNICMP strncasecmp
#define NUMBUFLEN 65
#define utf_ptr2char reference_utf_ptr2char
#define utf_ptr2len reference_utf_ptr2len
#define utf_iscomposing reference_utf_iscomposing
#define utf_composinglike reference_utf_composinglike
#define utfc_ptr2len reference_utfc_ptr2len
#define arabic_maycombine reference_arabic_maycombine
#define arabic_combine reference_arabic_combine
#define mb_copy_char reference_mb_copy_char
#define tabpage_index reference_tabpage_index
#define vim_strchr reference_vim_strchr
typedef utf8proc_int32_t GraphemeState;
#define GRAPHEME_STATE_INIT 0
static const char *skipwhite(const char *p){while(ascii_iswhite(*p))p++;return p;}
static bool p_arshape=true,p_tbidi=false;
static int tabpage_index(void *p){(void)p;return 3;}
static void *curtab;
static cmdmod_T cmdmod;
static char *vim_strchr(const char *p,int c){return strchr(p,c);}
static size_t allocated,freed,last_size;
static void *allocate(size_t n){allocated++;last_size=n;return malloc(n);}
static void release(void *p){if(p){freed++;free(p);}}
#define xmalloc allocate
static bool shape(void){return p_arshape&&!p_tbidi;}
static ReovimValueHost values;
static ReovimWindowHost windows;
static ReovimUserCommandHost user;
static ReovimAttributeHost attributes;
static ReovimModifierHost modifiers={.flags={CMOD_BROWSE,CMOD_CONFIRM,CMOD_HIDE,CMOD_KEEPALT,CMOD_KEEPJUMPS,CMOD_KEEPMARKS,CMOD_KEEPPATTERNS,CMOD_LOCKMARKS,CMOD_NOSWAPFILE,CMOD_UNSILENT,CMOD_NOAUTOCMD,CMOD_SANDBOX,CMOD_SILENT,CMOD_ERRSILENT},.splits={WSP_ABOVE,WSP_BELOW,WSP_BOT,WSP_TOP,WSP_VERT,WSP_HOR}};
typedef struct FixtureTab{struct FixtureTab *next;}FixtureTab;
static FixtureTab tabs[3]={{&tabs[1]},{&tabs[2]},{NULL}};static void *first_tab=&tabs[0],*current_tab=&tabs[2];
static ReovimExpansionHost host;
'''
a=mb.index('const uint8_t utf8len_tab[]');program+=mb[a:mb.index('\n};',a)+3]+'\n'
a=ar.index('enum {');program+=ar[a:ar.index('\n};',a)+3]+'\n'
for name in ['arabic_maycombine','arabic_combine']:program+=functions(ref/'arabic.c')[name][4]+'\n'
for name in ['utf_ptr2char','utf_ptr2len','utf_iscomposing','utf_composinglike','utfc_ptr2len','mb_copy_char']:program+=functions(ref/'mbyte.c')[name][4]+'\n'
for name in ['add_cmd_modifier','add_win_cmd_modifiers','uc_mods',*names]:
 body=original[name][4]
 for old in ['add_cmd_modifier','add_win_cmd_modifiers','uc_mods',*names]:body=re.sub(r'\b'+old+r'\b','reference_'+old,body)
 program+=body+'\n'
 if name in names:program+='extern '+re.search(r'extern (.*?);',native[name][3],re.S)[1]+';\n'
program+=r'''
extern size_t reovim_expansion_host_layout(size_t *,size_t);
extern size_t reovim_expansion_state_layout(size_t *,size_t);
static void layout(void){size_t got[14];size_t h[]={sizeof(ReovimExpansionHost),_Alignof(ReovimExpansionHost),offsetof(ReovimExpansionHost,user),offsetof(ReovimExpansionHost,attributes),offsetof(ReovimExpansionHost,modifiers),offsetof(ReovimExpansionHost,breaks),offsetof(ReovimExpansionHost,arabic)};assert(reovim_expansion_host_layout(got,14)==7);assert(memcmp(h,got,sizeof(h))==0);size_t s[]={sizeof(ReovimExpansionState),_Alignof(ReovimExpansionState),offsetof(ReovimExpansionState,argument),offsetof(ReovimExpansionState,arguments),offsetof(ReovimExpansionState,lengths),offsetof(ReovimExpansionState,count),offsetof(ReovimExpansionState,line1),offsetof(ReovimExpansionState,line2),offsetof(ReovimExpansionState,default_value),offsetof(ReovimExpansionState,address_count),offsetof(ReovimExpansionState,register_value),offsetof(ReovimExpansionState,force),offsetof(ReovimExpansionState,single_argument),offsetof(ReovimExpansionState,modifiers)};assert(reovim_expansion_state_layout(got,14)==14);assert(memcmp(s,got,sizeof(s))==0);}
static void configure(void){values.malloc=allocate;windows.values=&values;user.windows=&windows;attributes.compare=strncasecmp;windows.first_tab=&first_tab;windows.current_tab=&current_tab;windows.tab_next=offsetof(FixtureTab,next);modifiers.window_owner=&windows;host=(ReovimExpansionHost){.user=&user,.attributes=&attributes,.modifiers=&modifiers,.breaks=utf8proc_grapheme_break_stateful,.arabic=shape};}
static void split_compare(const char *arg,char **args,size_t *lengths,size_t argc){size_t cn=71,rn=71;char *c=reference_uc_split_args(arg,args,lengths,argc,&cn);size_t cs=last_size;char *r=reovim_uc_split_args(arg,(const char *const *)args,lengths,argc,&rn,&host);assert(cn==rn&&cs==last_size&&cn+1==last_size);assert(memcmp(c,r,cn+1)==0);release(c);release(r);}
static void token_compare(const char *code,const char *arg,int mode,int64_t number,int addresses){
 char *args[]={"one space","e\xcc\x81","\\quote\""};size_t lengths[]={9,1,7};ucmd_T cmd={.uc_def=number};exarg_T e={.arg=(char *)arg,.args=mode&4?args:NULL,.arglens=lengths,.argc=3,.argt=mode&1?EX_NOSPC:0,.forceit=(mode&2)!=0,.line1=number,.line2=number,.addr_count=addresses,.regname=mode&8?'a':0};
 ReovimExpansionState s={.argument=e.arg,.arguments=(const char *const *)e.args,.lengths=lengths,.count=e.argc,.line1=e.line1,.line2=e.line2,.default_value=cmd.uc_def,.address_count=e.addr_count,.register_value=e.regname,.force=e.forceit,.single_argument=(e.argt&EX_NOSPC)!=0,.modifiers={cmdmod.cmod_flags,cmdmod.cmod_split,cmdmod.cmod_tab,cmdmod.cmod_verbose}};
 char *cb=NULL,*rb=NULL;size_t cl=71,rl=71;size_t ca=allocated;size_t cn=reference_uc_check_code((char*)code,strlen(code),NULL,&cmd,&e,&cb,&cl);size_t cc=allocated-ca;ca=allocated;size_t rn=reovim_uc_check_code(code,strlen(code),NULL,&s,&rb,&rl,&host);assert(cn==rn&&cl==rl&&allocated-ca==cc);if(cb)assert(memcmp(cb,rb,cl+1)==0);
 for(int iteration=0;iteration<2;iteration++){
  char c[2048],r[2048];memset(c,0x73,sizeof(c));memset(r,0x73,sizeof(r));ca=allocated;cn=reference_uc_check_code((char*)code,strlen(code),c,&cmd,&e,&cb,&cl);cc=allocated-ca;ca=allocated;rn=reovim_uc_check_code(code,strlen(code),r,&s,&rb,&rl,&host);assert(cn==rn&&cl==rl&&allocated-ca==cc&&memcmp(c,r,sizeof(c))==0);
 }
 release(cb);release(rb);
}
int main(void){configure();layout();size_t count=0;
 const char *args[]={"","a","  a  b  ","one\\ two three","\\\\","\\ ","\\\t","trailing\\","quote\"","e\xcc\x81 中","\xd9\x84\xd8\xa7","\xf0\x9f\x91\xa9\xe2\x80\x8d\xf0\x9f\x92\xbb","\xfc\x80\x80\x80\x80\x80","\xffx"};
 const char *tokens[]={"<args>","<q-args>","<f-args>","<Q-ARGS>","<F-args>","<bang>","<q-bang>","<count>","<q-count>","<line1>","<q-line1>","<line2>","<range>","<mods>","<q-mods>","<reg>","<register>","<q-register>","<lt>","<q-lt>","<unknown>","<>","<q->"};
 int64_t numbers[]={INT64_MIN,INT64_MAX,-1,0,1,12345};
 for(int arabic=0;arabic<2;arabic++)for(int bidi=0;bidi<2;bidi++){
  p_arshape=arabic;p_tbidi=bidi;cmdmod=(cmdmod_T){.cmod_flags=CMOD_SILENT|CMOD_ERRSILENT|CMOD_KEEPALT,.cmod_split=WSP_VERT|WSP_BOT,.cmod_tab=4,.cmod_verbose=6};
  for(size_t a=0;a<ARRAY_SIZE(args);a++){split_compare(args[a],NULL,NULL,0);count++;
   for(size_t t=0;t<ARRAY_SIZE(tokens);t++)for(int mode=0;mode<16;mode++)for(size_t n=0;n<ARRAY_SIZE(numbers);n++){token_compare(tokens[t],args[a],mode,numbers[n],(int)n%3-1);count++;}
  }
 }
 char text[128];uint32_t random=0x825abcd;for(int run=0;run<20000;run++){
  random=random*1664525+1013904223;size_t n=random%64;for(size_t i=0;i<n;i++){random=random*1664525+1013904223;text[i]=(char)(random>>24);if(!text[i])text[i]='x';}text[n]=0;split_compare(text,NULL,NULL,0);count++;
 }
 char *explicit_args[]={"a space","e\xcc\x81","\xf0\x9f\x91\xa9\xe2\x80\x8d\xf0\x9f\x92\xbb","\\quote\""};size_t lengths[]={7,1,4,7};for(size_t n=0;n<=4;n++){split_compare("ignored",explicit_args,lengths,n);count++;}
 assert(allocated==freed);printf("%zu original quoting/token cases,21 ABI values,2 exact fallbacks passed\n",count);
}
'''
(out/'verify.c').write_text(program)
includes=['-I/opt/homebrew/include']+['-I'+str(root/p)for p in ['build/reovim/src/nvim/auto','upstream/neovim/src','build/reovim/include','build/reovim/cmake.config']]
archive=root/'build/reovim/rust/release/libreovim_core.a'
archives={'final':archive}
initial=root/'build/user-expansion-preopt/target/release/libreovim_core.a'
if initial.exists():archives['initial']=initial
for name,current in archives.items():
 subprocess.run(['cc','-std=gnu11','-O2','-fsanitize=address,undefined',*includes,str(out/'verify.c'),str(current),'-L/opt/homebrew/lib','-lutf8proc','-Wl,-dead_strip','-o',str(out/('verify-'+name))],check=True)
 subprocess.run([str(out/('verify-'+name))],check=True)
