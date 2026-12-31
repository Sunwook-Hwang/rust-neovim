# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Check exact C fallbacks, StringHost ABI and original controller contracts."""
from pathlib import Path
import json,re,subprocess
from foundations_native import functions,original_source
root=Path(__file__).resolve().parents[1];out=root/'build/options-strings-verify';out.mkdir(exist_ok=True)
rows=json.loads((root/'tests/options_strings.json').read_text())
native=functions(root/'upstream/neovim/src/nvim/optionstr.c');original=functions(original_source()/'optionstr.c')
for row in rows:
 body=native[row['function']][3];fallback=body.split('\n#else\n',1)[1].rsplit('\n#endif\n',1)[0]
 assert fallback.strip()==original[row['function']][3].strip(),row['function']
fields=['base','fileformats','fileformat_count','hidden_values','hidden_offset','colorcolumn_offset','slash_values','slash_global','slash_offset','short_flags','icon_flag','title_flag','diff_changed','compile_cap','encoding_getter','highlight_getter','event_getter','event_global']
program=r'''
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include "nvim/reovim_option_strings_defs.h"
#include "nvim/option.h"
struct chars_tab {schar_T *cp;String name;const char *def;const char *fallback;};
static char empty[]="";
#define empty_string_option empty
static const char *opt_ff_values[]={"unix","dos","mac"};
static const struct chars_tab fcs_tab[]={{.name={.data="fill",.size=4}},{.name={.data="other",.size=5}}};
static const struct chars_tab lcs_tab[]={{.name={.data="list",.size=4}},{.name={.data="next",.size=4}}};
static void *seen_window;
static char *seen_value;
static const char *check_colorcolumn(char *value,win_T *window) {seen_window=window;seen_value=value;return value[0]=='!'?"invalid":NULL;}
static int diff_result;
static int diffopt_changed(void) {return diff_result;}
#define FAIL 0
static const char *e_invarg="invalid";
typedef struct {char *b_p_csl;} fakebuf_T;
static char *p_csl;
static const char *opt_csl_values[]={"slash","backslash",NULL};
static const ReovimOptionHost flaghost={0};
extern int reovim_opt_strings_flags(const char *,const char **,unsigned *,bool,const ReovimOptionHost *);
#define OK 1
#define opt_strings_flags(v,l,o,b) reovim_opt_strings_flags(v,l,o,b,&flaghost)
'''
names=['did_set_completeslash','check_string_option','did_set_diffopt','get_fileformat_name','get_fillchars_name','get_listchars_name']
for name in names:
 body=original[name][4]
 if name=='did_set_completeslash':body=body.replace('buf_T','fakebuf_T')
 body=re.sub(r'\b'+name+r'\b','reference_'+name,body)
 body=re.sub(r'\bFUNC_ATTR_\w+\b','',body)
 program+=body+'\n'
 decl=re.search(r'extern (.*?);',native[name][3],re.S);assert decl,name
 program+='extern '+decl[1]+';\n'
expected=['sizeof(ReovimOptionStringHost)','_Alignof(ReovimOptionStringHost)']+['offsetof(ReovimOptionStringHost,'+f+')'for f in fields]
program+='extern size_t reovim_option_strings_layout(size_t *,size_t);\n'
program+='static void layout(void){size_t expected[]={'+','.join(expected)+'};size_t got['+str(len(expected))+'];assert(reovim_option_strings_layout(got,'+str(len(expected))+')=='+str(len(expected))+');assert(memcmp(got,expected,sizeof(got))==0);}\n'
program+=r'''
int main(void) {
 layout();size_t checks=0;win_T window={0};
 ReovimOptionHost base={.empty=empty,.invalid_argument=e_invarg,.fill_char_table=fcs_tab,.fill_char_table_count=2,.list_char_table=lcs_tab,.list_char_table_count=2};
 ReovimOptionStringHost host={.base=&base,.fileformats=opt_ff_values,.fileformat_count=3,.colorcolumn_offset=offsetof(win_T,w_p_cc),.diff_changed=diffopt_changed};
 for(int n=0;n<2;n++){char *c=n?"borrowed":NULL,*r=c;reference_check_string_option(&c);reovim_check_string_option(&r,&host);assert(c==r);checks++;}
 for(int n=0;n<12;n++){diff_result=n-4;assert(reference_did_set_diffopt(NULL)==reovim_did_set_diffopt(NULL,&host));checks++;}
 host.slash_values=opt_csl_values;host.slash_global=&p_csl;host.slash_offset=offsetof(fakebuf_T,b_p_csl);
 const char *slash_inputs[]={"","slash","backslash","slash,backslash","bad","SLASH"};
 for(int g=0;g<6;g++)for(int l=0;l<6;l++){
  fakebuf_T buffer={.b_p_csl=(char *)slash_inputs[l]};p_csl=(char *)slash_inputs[g];optset_T args={.os_buf=&buffer};
  assert(reference_did_set_completeslash(&args)==reovim_did_set_completeslash(&args,&host));checks++;
 }
 for(int i=0;i<20;i++){assert(reference_get_fileformat_name(NULL,i)==reovim_get_fileformat_name(NULL,i,&host));checks++;}
 for(int i=-5;i<20;i++){assert(reference_get_fillchars_name(NULL,i)==reovim_get_fillchars_name(NULL,i,&host));assert(reference_get_listchars_name(NULL,i)==reovim_get_listchars_name(NULL,i,&host));checks+=2;}
 printf("%zu original controller comparisons, 20 ABI values, 36 exact C fallbacks passed\n",checks);
}
'''
(out/'verify.c').write_text(program)
common=['cc','-std=gnu11','-O1','-g','-fsanitize=address,undefined','-I/opt/homebrew/include']+['-I'+str(root/p)for p in ['build/reovim/src/nvim/auto','upstream/neovim/src', 'tests/retired_headers','build/reovim/include','build/reovim/cmake.config']]
subprocess.run(common+[str(out/'verify.c'),str(root/'build/reovim/rust/release/libreovim_core.a'),'-Wl,-dead_strip','-o',str(out/'verify')],check=True)
subprocess.run([str(out/'verify')],check=True)
