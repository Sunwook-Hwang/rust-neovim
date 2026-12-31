# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Sanitized differential tests using the original Arabic and tabstop C bodies."""
import sys
from pathlib import Path
import re,subprocess
root=Path(__file__).resolve().parents[1];out=root/'build/abi';out.mkdir(exist_ok=True,parents=True)
def functions(s):
 pattern=r'^([A-Za-z_][^\n;{}]*?\b([A-Za-z_]\w*)\([^;{}]*?\))\n(?:  [^\n;{}]*\n)*\{'
 result={}
 for m in re.finditer(pattern,s,re.M):
  p=m.end();depth=1
  while depth:
   c=s[p]
   if s.startswith('//',p):p=s.index('\n',p);continue
   if s.startswith('/*',p):p=s.index('*/',p+2)+2;continue
   if c in '\"\'':
    quote=c;p+=1
    while True:
     if s[p]=='\\':p+=2;continue
     if s[p]==quote:p+=1;break
     p+=1
    continue
   depth+=(c=='{')-(c=='}');p+=1
  result[m[2]]=s[m.start():p]
 return result
arabic=(root/'upstream/neovim/src/nvim/arabic.c').read_text()
arabic=re.sub(r'^#include[^\n]*\n','',arabic,flags=re.M)
indent=functions((root/'upstream/neovim/src/nvim/indent.c').read_text())
bodies='\n'.join(indent[n] for n in ['tabstop_set','tabstop_at','tabstop_start','tabstop_fromto','tabstop_eq','tabstop_copy','tabstop_count','tabstop_first'])
bodies=bodies.replace('curbuf->b_p_ts','current_tabstop')
bodies=re.sub(r'\bemsg\(', 'test_emsg(', bodies)
bodies=re.sub(r'\bsemsg\(', 'test_semsg(', bodies)
code=r'''
#include <assert.h>
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdarg.h>
#include "nvim/reovim_shaping_indent_defs.h"
#define NUL 0
#define ARRAY_SIZE(a) (sizeof(a)/sizeof((a)[0]))
#define FUNC_ATTR_PURE
#define arabic_maycombine reference_arabic_maycombine
#define arabic_combine reference_arabic_combine
#define arabic_shape reference_arabic_shape
#define TABSTOP_MAX 9999
#define _(s) (s)
#define XFREE_CLEAR(p) do {free(p);(p)=NULL;} while(0)
#define ascii_isdigit(c) ((c)>='0'&&(c)<='9')
typedef int32_t colnr_T;
typedef int64_t OptInt;
extern int p_arshape,p_tbidi;
extern void *curbuf;
static unsigned char fake_curbuf[11000];
static int current_tabstop=8;
static const char e_positive[]="E487: Argument must be positive";
static const char e_invarg2[]="E475: Invalid argument: %s";
static char error[2048];
static void test_emsg(const char *s) {snprintf(error,sizeof(error),"%s",s);}
static void test_semsg(const char *s,...) {va_list ap;va_start(ap,s);vsnprintf(error,sizeof(error),s,ap);va_end(ap);}
static void *xmalloc(size_t n) {void *p=malloc(n);assert(p);return p;}
static void xfree(void *p) {free(p);}
'''+arabic+'\n'+bodies+r'''
extern int reovim_arabic_shape(int,int *,int,int,int,const ReovimArabicHost *);
extern int reovim_tabstop_at(int,int64_t,const int *,bool,const ReovimIndentHost *);
extern int reovim_tabstop_start(int,int,int *,const ReovimIndentHost *);
extern void reovim_tabstop_fromto(int,int,int,const int *,int *,int *,const ReovimIndentHost *);
extern bool reovim_tabstop_eq(const int *,const int *,const ReovimIndentHost *);
extern int *reovim_tabstop_copy(const int *,const ReovimIndentHost *);
extern int reovim_tabstop_count(int *,const ReovimIndentHost *);
extern int reovim_tabstop_first(int *,const ReovimIndentHost *);
static uint32_t seed=109753;
static uint32_t random_value(void) {seed=seed*1664525u+1013904223u;return seed;}
int main(void) {
 const ReovimArabicHost arabic_host={0};
 const ReovimIndentHost indent_host={0};
 curbuf=fake_curbuf;*(int64_t *)(fake_curbuf+10696)=current_tabstop;
 size_t cases=0;
 for(int option=0;option<4;option++) {
  p_arshape=option&1;p_tbidi=(option&2)!=0;
  for(size_t i=0;i<ARRAY_SIZE(achars);i++) for(size_t j=0;j<ARRAY_SIZE(achars);j++) {
   int c=(int)achars[i].c,prev=(int)achars[j].c;
   int next=(int)achars[random_value()%ARRAY_SIZE(achars)].c;
   for(int hidden=0;hidden<5;hidden++) {
    int composed[]={0,0x622,0x623,0x625,0x627};int a=composed[hidden],b=a;
    int previous=composed[random_value()%5];
    int native=arabic_shape(c,&a,prev,previous,next);
    int rust=reovim_arabic_shape(c,&b,prev,previous,next,&arabic_host);
    assert(native==rust&&a==b);cases++;
   }
  }
 }
 for(int run=0;run<100000;run++) {
  int values[12];values[0]=1+(int)(random_value()%10);
  for(int i=1;i<=values[0];i++)values[i]=1+(int)(random_value()%32);
  int *v=(run%7==0)?NULL:values;int col=(int)(random_value()%4096);int ts=1+(int)(random_value()%32);
  bool left=random_value()%2;
  assert(tabstop_at(col,ts,v,left)==reovim_tabstop_at(col,ts,v,left,&indent_host));
  assert(tabstop_start(col,ts,v)==reovim_tabstop_start(col,ts,v,&indent_host));
  int end=col+(int)(random_value()%512),a,b,c,d;
  tabstop_fromto(col,end,run%3?ts:0,v,&a,&b);reovim_tabstop_fromto(col,end,run%3?ts:0,v,&c,&d,&indent_host);assert(a==c&&b==d);
  int *copy=reovim_tabstop_copy(v,&indent_host);assert(tabstop_eq(v,copy)==reovim_tabstop_eq(v,copy,&indent_host));
  assert(tabstop_count(v)==reovim_tabstop_count(v,&indent_host));assert(tabstop_first(v)==reovim_tabstop_first(v,&indent_host));
  if(copy) {copy[1]++;assert(tabstop_eq(v,copy)==reovim_tabstop_eq(v,copy,&indent_host));}
  free(copy);cases+=7;
 }
 printf("%zu original C/Rust Arabic and tabstop kernel comparisons passed\n",cases);
}
'''
source=out/'regex_kernels.c';source.write_text(code)
subprocess.run(['cargo','build','--release','--offline','--locked'],cwd=root,check=True)
subprocess.run(['cargo','test','--offline','--locked','--lib','indent_host_tests'],cwd=root,check=True)
shim_src = out / 'regex_kernels_shim.rs'
shim_lib = out / 'libregex_kernels_shim.a'
shim_src.write_text(r'''
#![allow(clippy::missing_safety_doc)]
use reovim_core::regex::{self as r, ArabicHost, IndentHost};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_arabic_shape(c: i32, c1p: *mut i32, prev_c: i32, prev_c1: i32, next_c: i32, host: *const ArabicHost) -> i32 {
    unsafe { r::reovim_arabic_shape(c, c1p, prev_c, prev_c1, next_c, host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tabstop_at(col: i32, ts: i64, vts: *const i32, left: bool, host: *const IndentHost) -> i32 {
    unsafe { r::reovim_tabstop_at(col, ts, vts, left, host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tabstop_start(col: i32, ts: i32, vts: *mut i32, host: *const IndentHost) -> i32 {
    unsafe { r::reovim_tabstop_start(col, ts, vts, host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tabstop_fromto(start_col: i32, end_col: i32, ts_arg: i32, vts: *const i32, ntabs: *mut i32, nspcs: *mut i32, host: *const IndentHost) {
    unsafe { r::reovim_tabstop_fromto(start_col, end_col, ts_arg, vts, ntabs, nspcs, host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tabstop_eq(ts1: *const i32, ts2: *const i32, host: *const IndentHost) -> bool {
    unsafe { r::reovim_tabstop_eq(ts1, ts2, host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tabstop_copy(oldts: *const i32, host: *const IndentHost) -> *mut i32 {
    unsafe { r::reovim_tabstop_copy(oldts, host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tabstop_count(ts: *mut i32, host: *const IndentHost) -> i32 {
    unsafe { r::reovim_tabstop_count(ts, host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tabstop_first(ts: *mut i32, host: *const IndentHost) -> i32 {
    unsafe { r::reovim_tabstop_first(ts, host) }
}
''')
subprocess.run([
    'rustc', '--crate-type=staticlib', '--edition=2024', '-O',
    str(shim_src),
    '--extern', f'reovim_core={root}/target/release/libreovim_core.rlib',
    "-L", f"dependency={root}/target/release/deps", *[a for d in (root / "target/release/build").glob("*/*/out") for a in ("-L", f"dependency={d}")],
    '-o', str(shim_lib),
], check=True)
subprocess.run(['cc','-std=gnu11','-O1','-g','-fsanitize=address,undefined','-I'+str(root/'upstream/neovim/src'), '-I' + str(root / 'tests/retired_headers'),str(source),str(shim_lib), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else ['-Wl,--gc-sections']),'-o',str(out/'regex_kernels')],check=True)
subprocess.run([str(out/'regex_kernels')],check=True)
