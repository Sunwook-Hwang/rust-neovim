from pathlib import Path
import argparse,os,re,subprocess,sys
parser=argparse.ArgumentParser()
parser.add_argument('--no-sanitize',action='store_true')
parser.add_argument('--build-dir',default=os.environ.get('REOVIM_BUILD_DIR',''))
args=parser.parse_args()
linker_flags=['-Wl,-dead_strip'] if sys.platform=='darwin' else ['-Wl,--gc-sections','-pthread']
r=Path(__file__).resolve().parents[1];out=r/'build/abi';out.mkdir(exist_ok=True)
build_dir=Path(args.build_dir) if args.build_dir else r/'build/reovim'
if not build_dir.is_absolute(): build_dir=r/build_dir
def function(text,name):
 m=re.search(r'^(?![ \t]*/)[A-Za-z_][^;\n]*\b'+name+r'\([^;]*?\n\{',text,re.M);assert m,name
 return text[m.start():text.index('\n}\n',m.end())+3]+'\n'
init='ReovimValueHost host={0};\n'
source='''#include <stdint.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <assert.h>
#include <sys/mman.h>
#include <unistd.h>
#include "nvim/reovim_value_defs.h"
extern bool reovim_tv_blob_equal(const ReovimValueHost *,const blob_T *,const blob_T *);
#undef FUNC_ATTR_PURE
#undef FUNC_ATTR_WARN_UNUSED_RESULT
#undef FUNC_ATTR_ALWAYS_INLINE
#undef FUNC_ATTR_NONNULL_ALL
#define FUNC_ATTR_PURE
#define FUNC_ATTR_WARN_UNUSED_RESULT
#define FUNC_ATTR_ALWAYS_INLINE
#define FUNC_ATTR_NONNULL_ALL
'''
h=(r/'upstream/neovim/src/nvim/eval/typval.h').read_text();source+=function(h,'tv_blob_len')+function(h,'tv_blob_get');source+=function((r/'upstream/neovim/src/nvim/eval/typval.c').read_text(),'tv_blob_equal').replace('tv_blob_equal(', 'reference_tv_blob_equal(',1)
source+='''static uint64_t state=934571;
static uint64_t random_bits(void){state^=state<<13;state^=state>>7;state^=state<<17;return state;}
int main(void){
'''+init+'''unsigned char a[32768],b[32768];size_t checks=0;
for(int pass=0;pass<200000;pass++){
 int len=random_bits()%8193,off=random_bits()%16;for(int i=0;i<len+off;i++)a[i]=(unsigned char)random_bits();memcpy(b,a,sizeof(a));
 int mode=pass%7;if(len&&mode==1)b[0]^=1;if(len&&mode==2)b[len-1]^=1;if(len&&mode==3)b[len/2]^=1;
 blob_T left={.bv_ga={.ga_data=a,.ga_len=len}},right={.bv_ga={.ga_data=mode==4?a+off:b,.ga_len=mode==5?len+1:len}};
 const blob_T *other=mode==6?&left:&right;assert(reference_tv_blob_equal(&left,other)==reovim_tv_blob_equal(&host,&left,other));checks++;
}
blob_T empty={0};assert(reovim_tv_blob_equal(&host,NULL,NULL));assert(reovim_tv_blob_equal(&host,&empty,NULL));assert(reovim_tv_blob_equal(&host,NULL,&empty));checks+=3;
size_t page=(size_t)sysconf(_SC_PAGESIZE);void *pa=mmap(NULL,page*2,PROT_READ|PROT_WRITE,MAP_ANON|MAP_PRIVATE,-1,0),*pb=mmap(NULL,page*2,PROT_READ|PROT_WRITE,MAP_ANON|MAP_PRIVATE,-1,0);assert(pa!=MAP_FAILED&&pb!=MAP_FAILED);assert(!mprotect((char *)pa+page,page,PROT_NONE));assert(!mprotect((char *)pb+page,page,PROT_NONE));
for(size_t len=1;len<=page;len++){
 unsigned char *a=(unsigned char *)pa+page-len,*b=(unsigned char *)pb+page-len;memset(a,42,len);memset(b,42,len);
 blob_T left={.bv_ga={.ga_data=a,.ga_len=(int)len}},right={.bv_ga={.ga_data=b,.ga_len=(int)len}};
 assert(reference_tv_blob_equal(&left,&right)==reovim_tv_blob_equal(&host,&left,&right));checks++;
 b[len-1]^=1;assert(reference_tv_blob_equal(&left,&right)==reovim_tv_blob_equal(&host,&left,&right));checks++;
}
munmap(pa,page*2);munmap(pb,page*2);printf("%zu actual C/Rust blob equality comparisons passed, including guard pages and overlap\\n",checks);
}
'''
(out/'historical_blob_equal_abi.c').write_text(source)
subprocess.run(['cc','-O1','-g',]+([] if args.no_sanitize else ['-fsanitize=address,undefined'])+['-I'+str(r/'upstream/neovim/src'), '-I' + str(r / 'tests/retired_headers'),'-I'+str(build_dir/'include'),'-I'+str(build_dir/'cmake.config'),str(out/'historical_blob_equal_abi.c'),str(r/'target/release/libreovim_core.a'),*linker_flags,'-o',str(out/'historical_blob_equal_abi')],check=True)
subprocess.run([str(out/'historical_blob_equal_abi')],check=True)
