# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare the ported Unicode width/class/encoding bundle to pinned C branches."""
import sys
from pathlib import Path
import subprocess, shlex, sys
root=Path(__file__).resolve().parents[1]
out=root/'build/abi';out.mkdir(parents=True,exist_ok=True)
mb=(root/'upstream/neovim/src/nvim/mbyte.c').read_text()
cs=(root/'upstream/neovim/src/nvim/charset.c').read_text()
def function(text,signature):
 a=text.index(signature);return text[a:text.index('\n}\n',a)+3]+'\n'
a=mb.index('const uint8_t utf8len_tab[]');table=mb[a:mb.index('\n};',a)+3]
header='''
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include <assert.h>
#include <string.h>
#include <stdio.h>
#include <stdlib.h>
#include <utf8proc.h>
#define FUNC_ATTR_PURE
#define FUNC_ATTR_CONST
#define FUNC_ATTR_WARN_UNUSED_RESULT
#define FUNC_ATTR_NONNULL_ARG(...)
#define FUNC_ATTR_NONNULL_ALL
#define EXPECT(a,b) (a)
#define ARRAY_SIZE(a) (sizeof(a)/sizeof(*(a)))
#define NUL 0
#define CT_PRINT_CHAR 0x10
#define GET_CHARTAB_TAB(t,c) ((t)[(unsigned)(c)>>6] & (1ull<<((c)&63)))
#define MB_BYTE2LEN(c) utf8len_tab[c]
static bool ascii_iswhite(int c) { return c==9 || c==32; }
static uint8_t g_chartab[256];
static bool p_arshape=true,p_tbidi=false;
typedef utf8proc_int32_t GraphemeState;
#define GRAPHEME_STATE_INIT 0
static bool p_emoji;
static char *p_ambw="single";
typedef struct { int first,last; } interval;
typedef struct { int64_t first,last; char width; } cw_interval_T;
static cw_interval_T *cw_table;
static size_t cw_table_size;
typedef struct { const uint8_t *chartab; const cw_interval_T *intervals; size_t count; bool ambiguous,emoji; } ReovimWidthOptions;
typedef struct { int32_t value,len; } CharInfo;
static int utf_class_tab(int,const uint64_t *);
static bool utf_printable(int);
extern bool reovim_utf_printable(int);
extern bool reovim_isprint(int,const uint8_t *);
extern bool reovim_isword(int,const uint64_t *,uint32_t (*)(int));
extern int reovim_utf_char2bytes(int,char *);
extern int reovim_cw_value(int,const cw_interval_T *,size_t);
extern int reovim_utf_char2cells(int,const ReovimWidthOptions *,uint32_t (*)(int));
extern int reovim_utf_class(int,const uint64_t *,uint32_t (*)(int));
extern int reovim_mb_class(const char *,const uint64_t *,uint32_t (*)(int));
extern bool reovim_utf_ambiguous(const char *,uint32_t (*)(int));
extern size_t reovim_string_cells(const char *,size_t,bool,const ReovimWidthOptions *,uint32_t (*)(int),bool (*)(int,int,GraphemeState *),bool);
extern int reovim_unicode_ptr2cells(const char *,const ReovimWidthOptions *,uint32_t (*)(int));
extern int reovim_unicode_ptr2cells_len(const char *,int,const ReovimWidthOptions *,uint32_t (*)(int));
'''
body=table+'\n'
for sig in ('int utf_ptr2char(', 'int32_t utf_ptr2CharInfo_impl(', 'int utf_ptr2len(', 'int utf_ptr2len_len(', 'int utf_char2bytes('):body+=function(mb,sig)
body+='''static CharInfo utf_ptr2CharInfo(const char *p) {
 int first=(uint8_t)*p,len=utf8len_tab[first];
 int c=first<128?first:utf_ptr2CharInfo_impl((const uint8_t *)p,len);
 return (CharInfo){c,c<0?1:len};
}
'''
body+=function(mb,'static bool prop_is_emojilike(')
# Use the portable actual C printable branch; the SSE2 branch has the same intervals.
portable=mb[mb.index('static bool intable('):]
body+=function(portable,'static bool intable(').replace('struct interval','interval')
body+=function(portable,'bool utf_printable(').replace('struct interval','interval')
body+=function(cs,'bool vim_isprintc(')
body+=function(cs,'bool vim_iswordc_tab(')
body+=function(mb,'static int cw_value(')
body+=function(mb,'int utf_char2cells(')
body+='static int char2cells(int c) {return g_chartab[c&255]&7;}\n'
for sig in ('int utf_ptr2cells(', 'int utf_ptr2cells_len(', 'int utf_class_tab(', 'int mb_get_class_tab(', 'bool utf_ambiguous_width('):body+=function(mb,sig)
body+=r'''
uint32_t reovim_unicode_property(int c)
{
  const utf8proc_property_t *p = utf8proc_get_property(c);
  return (uint32_t)p->charwidth | (p->ambiguous_width ? 4U : 0U)
         | (prop_is_emojilike(p) ? 8U : 0U);
}
'''
arabic=(root/'upstream/neovim/src/nvim/arabic.c').read_text()
a=arabic.index('enum {');body+=arabic[a:arabic.index('\n};',a)+3]+'\n'
for sig in ('bool arabic_maycombine(', 'bool arabic_combine('):body+='static '+function(arabic,sig)
for sig in ('bool utf_composinglike(', 'int utfc_ptr2len(', 'int utfc_ptr2len_len(', 'size_t mb_string2cells(', 'size_t mb_string2cells_len('):body+=function(mb,sig)

body += r'''
static bool bridge_isprint(int c) {
  if (c < 0x100) { return c > 0 && (g_chartab[c] & CT_PRINT_CHAR); }
  return reovim_isprint(c, g_chartab);
}
static int bridge_mb_class(const char *p, const uint64_t *chartab) {
  if (MB_BYTE2LEN((uint8_t)p[0]) == 1) {
    if (p[0] == NUL || ascii_iswhite(p[0])) { return 0; }
    return vim_iswordc_tab((uint8_t)p[0], chartab) ? 2 : 1;
  }
  return reovim_mb_class(p, chartab, reovim_unicode_property);
}
'''
(out/'unicode_abi.c').write_text(header+body+(root/'tests/unicode_abi.c').read_text())
if '--fixture-only' in sys.argv: sys.exit(0)
flags=shlex.split(subprocess.check_output(['pkg-config','--cflags','--libs','libutf8proc'],text=True))
subprocess.run(['cargo','build','--release','--offline','--locked'],cwd=root,check=True)
shim_src = out / 'unicode_shim.rs'
shim_lib = out / 'libunicode_shim.a'
shim_src.write_text(r'''
#![allow(clippy::missing_safety_doc)]
use reovim_core::grapheme::Break;
use reovim_core::unicode::{self as u, CellInterval, Property, WidthOptions};

#[unsafe(no_mangle)]
pub extern "C" fn reovim_utf_printable(c: i32) -> bool { u::reovim_utf_printable(c) }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_isprint(c: i32, chartab: *const u8) -> bool { unsafe { u::reovim_isprint(c, chartab) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cw_value(c: i32, table: *const CellInterval, count: usize) -> i32 { unsafe { u::reovim_cw_value(c, table, count) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_char2cells(c: i32, options: *const WidthOptions, property: Property) -> i32 { unsafe { u::reovim_utf_char2cells(c, options, property) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_class(c: i32, chartab: *const u64, property: Property) -> i32 { unsafe { u::reovim_utf_class(c, chartab, property) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_ambiguous(p: *const u8, property: Property) -> bool { unsafe { u::reovim_utf_ambiguous(p, property) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_char2bytes(c: i32, buf: *mut u8) -> i32 {
    let mut tmp = [0u8; 6];
    let n = u::char2bytes_slice(c, &mut tmp);
    unsafe { core::slice::from_raw_parts_mut(buf, n).copy_from_slice(&tmp[..n]) };
    n as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_unicode_ptr2cells(p: *const u8, o: *const WidthOptions, property: Property) -> i32 { unsafe { u::reovim_unicode_ptr2cells(p, o, property) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_unicode_ptr2cells_len(p: *const u8, size: i32, o: *const WidthOptions, property: Property) -> i32 { unsafe { u::reovim_unicode_ptr2cells_len(p, size, o, property) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_isword(c: i32, chartab: *const u64, property: Property) -> bool { unsafe { u::reovim_isword(c, chartab, property) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mb_class(p: *const u8, chartab: *const u64, property: Property) -> i32 { unsafe { u::reovim_mb_class(p, chartab, property) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_string_cells(p: *const u8, size: usize, bounded: bool, o: *const WidthOptions, property: Property, breaks: Break, arabic: bool) -> usize { unsafe { u::reovim_string_cells(p, size, bounded, o, property, breaks, arabic) } }
''')
subprocess.run([
    'rustc', '--crate-type=staticlib', '--edition=2024', '-O',
    str(shim_src),
    '--extern', f'reovim_core={root}/target/release/libreovim_core.rlib',
    "-L", f"dependency={root}/target/release/deps", *[a for d in (root / "target/release/build").glob("*/*/out") for a in ("-L", f"dependency={d}")],
    '-o', str(shim_lib),
], check=True)
subprocess.run(['cc','-O1','-g','-fsanitize=address,undefined',str(out/'unicode_abi.c'),str(shim_lib), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),*flags,'-o',str(out/'unicode_abi')],check=True)
subprocess.run([str(out/'unicode_abi')],check=True)
