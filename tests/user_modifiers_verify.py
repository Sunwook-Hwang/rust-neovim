# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare exact original modifier controllers, scalar state, masks and full output storage."""
from pathlib import Path
import re,subprocess,json
from foundations_native import functions,original_source
root=Path(__file__).resolve().parents[1];out=root/'build/user-modifiers-verify';out.mkdir(exist_ok=True)
names=['add_cmd_modifier','add_win_cmd_modifiers','uc_mods']
original=functions(original_source()/'usercmd.c');native=functions(root/'upstream/neovim/src/nvim/usercmd.c')
for name in names:
 assert native[name][3].split('\n#else\n',1)[1].rsplit('\n#endif\n',1)[0].strip()==original[name][3].strip(),name
program=r'''
#include <assert.h>
#include <limits.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include "auto/config.h"
#include "nvim/ascii_defs.h"
#include "nvim/ex_cmds_defs.h"
#include "nvim/window.h"
#include "nvim/usercmd.h"
#include "nvim/reovim_user_command_defs.h"
#define NUMBUFLEN 65
static int tab_index=3;
#define tabpage_index controlled_tabpage_index
static int tabpage_index(void *p){(void)p;return tab_index;}
static void *curtab;
typedef struct FixtureTab{struct FixtureTab *next;}FixtureTab;
static FixtureTab tabs[3]={{&tabs[1]},{&tabs[2]},{NULL}};static void *first_tab=&tabs[0],*current_tab=&tabs[2];
static ReovimWindowHost windows={.first_tab=&first_tab,.current_tab=&current_tab,.tab_next=offsetof(FixtureTab,next)};
static ReovimModifierHost host={
 .flags={CMOD_BROWSE,CMOD_CONFIRM,CMOD_HIDE,CMOD_KEEPALT,CMOD_KEEPJUMPS,CMOD_KEEPMARKS,CMOD_KEEPPATTERNS,CMOD_LOCKMARKS,CMOD_NOSWAPFILE,CMOD_UNSILENT,CMOD_NOAUTOCMD,CMOD_SANDBOX,CMOD_SILENT,CMOD_ERRSILENT},
 .splits={WSP_ABOVE,WSP_BELOW,WSP_BOT,WSP_TOP,WSP_VERT,WSP_HOR},.window_owner=&windows};
'''
for name in names:
 body=original[name][4]
 for old in names:body=re.sub(r'\b'+old+r'\b','reference_'+old,body)
 program+=body+'\n'
 decl=re.search(r'extern (.*?);',native[name][3],re.S);program+='extern '+decl[1]+';\n'
program+=r'''
extern size_t reovim_modifiers_layout(size_t *,size_t);
extern size_t reovim_modifier_host_layout(size_t *,size_t);
static void layout(void){
 size_t expected[]={sizeof(ReovimCommandModifiers),_Alignof(ReovimCommandModifiers),offsetof(ReovimCommandModifiers,flags),offsetof(ReovimCommandModifiers,split),offsetof(ReovimCommandModifiers,tab),offsetof(ReovimCommandModifiers,verbose)};size_t got[6];assert(reovim_modifiers_layout(got,6)==6);assert(memcmp(got,expected,sizeof(got))==0);
 size_t h[]={sizeof(ReovimModifierHost),_Alignof(ReovimModifierHost),offsetof(ReovimModifierHost,window_owner),offsetof(ReovimModifierHost,flags),offsetof(ReovimModifierHost,splits)};assert(reovim_modifier_host_layout(got,6)==5);assert(memcmp(got,h,sizeof(h))==0);
}
static void compare(int flags,int split,int tab,int verbose,bool quote){
 cmdmod_T cmod={.cmod_flags=flags,.cmod_split=split,.cmod_tab=tab,.cmod_verbose=verbose};ReovimCommandModifiers state={flags,split,tab,verbose};char c[512],r[512];memset(c,0x73,sizeof(c));memset(r,0x73,sizeof(r));
 size_t n=reference_uc_mods(c,&cmod,quote);assert(reovim_uc_mods(r,&state,quote,&host)==n);assert(memcmp(c,r,sizeof(c))==0);
 assert(reference_uc_mods(NULL,&cmod,quote)==n);assert(reovim_uc_mods(NULL,&state,quote,&host)==n);
 for(int m=0;m<2;m++){
  memset(c,0x73,sizeof(c));memset(r,0x73,sizeof(r));strcpy(c,"prefix");strcpy(r,"prefix");bool cm=m,rm=m;n=reference_add_win_cmd_modifiers(c,&cmod,&cm);assert(reovim_add_win_cmd_modifiers(r,&state,&rm,&host)==n);assert(cm==rm&&memcmp(c,r,sizeof(c))==0);
  cm=rm=m;assert(reference_add_win_cmd_modifiers(NULL,&cmod,&cm)==n);assert(reovim_add_win_cmd_modifiers(NULL,&state,&rm,&host)==n);assert(cm==rm);
 }
}
static double now(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec+t.tv_nsec/1e9;}
static volatile size_t sink;
int main(int argc,char **argv){(void)argv;
 if(argc>1){
  for(int condition=0;condition<6;condition++){
   cmdmod_T c={.cmod_flags=condition==0?0:condition==1?CMOD_SILENT:0x3fff,.cmod_split=condition>=3?0xfe:0,.cmod_tab=condition>=4?INT_MAX:0,.cmod_verbose=condition>=4?INT_MAX:0};ReovimCommandModifiers r={c.cmod_flags,c.cmod_split,c.cmod_tab,c.cmod_verbose};char buf[512];size_t result=0;int loops=300000;double start=now();
   for(int i=0;i<loops;i++){
    asm volatile("" : "+m"(c), "+m"(r) :: "memory");
#ifdef USE_RUST
    result+=reovim_uc_mods(condition==5?NULL:buf,&r,false,&host);
#else
    result+=reference_uc_mods(condition==5?NULL:buf,&c,false);
#endif
    asm volatile("" :: "m"(buf) : "memory");
   }
   sink=result;printf("%d %.6f\n",condition,(now()-start)*1e9/loops);
  }return 0;
 }
 layout();size_t count=0;
 for(int flags=0;flags<0x4000;flags++){compare(flags,(flags*19)&255,flags%7,(flags%11)-2,flags&1);count++;}
 int edge[]={INT_MIN,-1,0,1,2,3,4,INT_MAX};
 for(size_t i=0;i<ARRAY_SIZE(edge);i++)for(size_t j=0;j<ARRAY_SIZE(edge);j++)for(int quote=0;quote<2;quote++){compare(INT_MAX,INT_MIN|255,edge[i],edge[j],quote);count++;}
 const char *words[]={"","silent","space text","\xe4\xb8\xad","\\quote\""};
 for(size_t i=0;i<ARRAY_SIZE(words);i++)for(int m=0;m<2;m++){
  char c[512],r[512];memset(c,0x73,sizeof(c));memset(r,0x73,sizeof(r));strcpy(c,"prefix");strcpy(r,"prefix");bool cm=m,rm=m;size_t n=reference_add_cmd_modifier(c,(char*)words[i],&cm);assert(reovim_add_cmd_modifier(r,words[i],&rm)==n);assert(cm==rm&&memcmp(c,r,sizeof(c))==0);cm=rm=m;assert(reference_add_cmd_modifier(NULL,(char*)words[i],&cm)==n);assert(reovim_add_cmd_modifier(NULL,words[i],&rm)==n);assert(cm==rm);count++;
 }
 printf("%zu original modifier state cases, 11 ABI values and 3 exact fallbacks passed\n",count);
}
'''
(out/'verify.c').write_text(program)
includes=['-I/opt/homebrew/include']+['-I'+str(root/p)for p in ['build/reovim/src/nvim/auto','upstream/neovim/src','build/reovim/include','build/reovim/cmake.config']]
archive=root/'build/reovim/rust/release/libreovim_core.a'
archives={'final':archive}
initial=root/'build/user-modifiers-preopt/target/release/libreovim_core.a'
if initial.exists():archives['initial']=initial
for name,current in archives.items():
 subprocess.run(['cc','-std=gnu11','-O2','-fsanitize=address,undefined',*includes,str(out/'verify.c'),str(current),'-Wl,-dead_strip','-o',str(out/('verify-'+name))],check=True)
 subprocess.run([str(out/('verify-'+name))],check=True)
