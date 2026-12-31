# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare rendering calculations with C branches extracted from the pinned sources."""
import sys
from pathlib import Path
import argparse
parser = argparse.ArgumentParser()
parser.add_argument("--benchmark", action="store_true")
args = parser.parse_args()
import subprocess, shlex
root = Path(__file__).resolve().parents[1]
out = root / 'build/abi'; out.mkdir(parents=True, exist_ok=True)
src = root / 'upstream/neovim/src/nvim'
hl = (src / 'highlight.c').read_text(); mb = (src / 'mbyte.c').read_text()
def function(text, signature):
    a = text.index(signature); return text[a:text.index('\n}\n', a) + 3] + '\n'
def section(text, start, end):
    a = text.index(start); return text[a:text.index(end, a)]
def table(text, signature):
    a = text.index(signature); return text[a:text.index('\n};', a) + 3] + '\n'
defs = (src / 'highlight_defs.h').read_text()
header = '''
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <assert.h>
#include <utf8proc.h>
#define FUNC_ATTR_PURE
#define FUNC_ATTR_NONNULL_ALL
#define FUNC_ATTR_NONNULL_ARG(...)
#define FUNC_ATTR_WARN_UNUSED_RESULT
#define FUNC_ATTR_ALWAYS_INLINE
#define EXPECT(a,b) (a)
#define NUL 0
#define TAB 9
#define MAXCOL 0x7fffffff
#define MAX_SCHAR_SIZE 32
#define GRAPHEME_STATE_INIT 0
typedef int32_t RgbValue;
typedef int32_t colnr_T;
typedef int64_t OptInt;
typedef uint32_t schar_T;
typedef utf8proc_int32_t GraphemeState;
static bool p_arshape = true, p_tbidi = false;
static int normal_fg=-1, normal_bg=-1, normal_sp=-1;
static char *p_bg="dark";
#define HL_SET_DEFAULT_COLORS(fg,bg,sp) do { \\
 bool dark = *p_bg == 'd'; \\
 fg = fg != -1 ? fg : (dark ? 0xffffff : 0); \\
 bg = bg != -1 ? bg : (dark ? 0 : 0xffffff); \\
 sp = sp != -1 ? sp : 0xff0000; } while(0)
'''
header += section(defs,'typedef enum {','} HlAttrFlags;') + '} HlAttrFlags;\n'
a = defs.index('typedef struct {'); b = defs.index('} HlAttrs;', a)
header += defs[a:b] + '} HlAttrs;\n'
mdefs = (src / 'mbyte_defs.h').read_text(); a=mdefs.index('typedef struct {\n  int32_t value;'); b=mdefs.index('} StrCharInfo;',a)
header += mdefs[a:b] + '} StrCharInfo;\n'
header += '''
extern void reovim_hl_combine(const HlAttrs *, const HlAttrs *, HlAttrs *);
extern void reovim_hl_force_colors(HlAttrs *, int, int, int, bool);
extern void reovim_hl_blend(const HlAttrs *, const HlAttrs *, const HlAttrs *, const HlAttrs *, bool, HlAttrs *);
extern int reovim_rgb_blend(int, int, int);
extern int reovim_rgb2cterm(int);
extern int reovim_cterm2rgb(int);
extern int reovim_cterm_blend(int, int16_t, int16_t);
extern int reovim_tabstop_padding(int, int64_t, const int32_t *);
extern bool reovim_in_win_border(int, int, int);
extern schar_T reovim_utfc_ptr2schar(const char *, int *, bool (*)(int), bool (*)(int, int, GraphemeState *), schar_T (*)(const char *, size_t));
extern schar_T reovim_utfc_ptrlen2schar(const char *, int, int *, bool (*)(int), bool (*)(int, int, GraphemeState *), schar_T (*)(const char *, size_t));
extern schar_T reovim_utfc_ptr2schar_direct(const char *, int *, bool (*)(int), bool (*)(int,int,GraphemeState *), bool, schar_T (*)(const char *,size_t));
extern schar_T reovim_utfc_ptrlen2schar_direct(const char *, int, int *, bool (*)(int), bool (*)(int,int,GraphemeState *), bool, schar_T (*)(const char *,size_t));
extern StrCharInfo reovim_utfc_next_direct(StrCharInfo, bool (*)(int,int,GraphemeState *), bool);
extern schar_T reovim_utfc_decode_direct(const char *, int *, int *, bool (*)(int), bool (*)(int,int,GraphemeState *), bool, schar_T (*)(const char *,size_t));
extern schar_T reovim_utfc_decode(const char *, int *, int *, bool (*)(int), bool (*)(int, int, GraphemeState *), schar_T (*)(const char *, size_t));
extern StrCharInfo reovim_utfc_next_impl(StrCharInfo, bool (*)(int, int, GraphemeState *));
static int hl_cterm2rgb_color(int);
static int hl_rgb2cterm_color(int);
static schar_T schar_from_buf_first(const char *, size_t, bool);
static uint64_t stored_hash;
static size_t stored_len;
static schar_T schar_from_buf(const char *p, size_t len) {
 if (len <= 4) { schar_T result=0; memcpy(&result,p,len); return result; }
 stored_len=len; stored_hash=0;
 for (size_t i=0;i<len;i++) stored_hash=stored_hash*101+(unsigned char)p[i];
 return 0x123456ff;
}
'''
body=''
for signature in ('static int32_t hl_combine_ae(', 'static HlAttrs get_colors_force(',
                  'static int rgb_blend(', 'static int cterm_blend(', 'static int hl_rgb2cterm_color(', 'static int hl_cterm2rgb_color('):
    body += function(hl,signature)
# Both functions are now ported whole, so their C branches run to the attribute-table
# registration. Extract only the attribute calculation that precedes it.
body += 'static HlAttrs c_combine(HlAttrs char_aep, HlAttrs prim_aep) {\n'
body += section(hl,'  // start with low-priority attribute','\n  id = get_attr_entry(') + '\nreturn new_en; }\n'
a=hl.index('int hl_blend_attrs('); portion=hl[a:]
body += 'static HlAttrs c_blend(HlAttrs battrs_raw, HlAttrs fattrs_raw, HlAttrs battrs, HlAttrs fattrs, bool through_value) { HlAttrs cattrs; bool *through=&through_value; int ratio=fattrs.hl_blend;\n'
body += section(portion,'  if (*through) {','\n  HlKind kind =') + '\nreturn cattrs; }\n'
body += table(mb,'const uint8_t utf8len_tab[]')
arabic = (src / 'arabic.c').read_text()
body += table(arabic,'enum {')
for sig in ('bool arabic_maycombine(', 'bool arabic_combine('): body += 'static ' + function(arabic,sig)
for sig in ('int utf_ptr2char(', 'int32_t utf_ptr2CharInfo_impl(', 'int utf_ptr2len(', 'int utf_ptr2len_len(', 'bool utf_iscomposing_first(',
            'bool utf_composinglike(', 'bool utf_iscomposing(', 'int utfc_ptr2len(', 'int utfc_ptr2len_len(', 'schar_T utfc_ptr2schar(',
            'schar_T utfc_ptrlen2schar(', 'static schar_T schar_from_buf_first(', 'StrCharInfo utfc_next_impl('):
    body += function(mb,sig)
body += function((src/'indent.c').read_text(), 'int tabstop_padding(')
body += '''
static uint8_t g_chartab[256];
typedef struct { OptInt b_p_ts; const colnr_T *b_p_vts_array; } buf_T;
typedef struct { buf_T *w_buffer; bool w_p_wrap; int w_view_width; int off1; int off2; } win_T;
typedef struct { win_T *win; char *line; bool use_tabstop; } CharsizeArg;
typedef struct { int width; int head; } CharSize;
typedef struct { bool use_tabstop; bool wrap; bool emoji; int32_t width1, width2; int64_t tabstop; const int32_t *vartabs; const uint8_t *chartab; } ReovimLineOptions;
extern int reovim_linesize_fast(char *, int, int, const ReovimLineOptions *, int (*)(int), bool (*)(int,int,GraphemeState *), bool (*)(int));
#define kInvalidByteCells 4
static int win_col_off(win_T *wp) { return wp->off1; }
static int win_col_off2(win_T *wp) { return wp->off2; }
static int utf_ptr2cells(const char *p) { int c=utf_ptr2char(p); return c <= 0 ? 4 : c < 128 ? g_chartab[c] & 7 : c % 3 == 0 ? 2 : 1; }
static int width_from_code(int c) { return c >= 128 && c % 3 == 0 ? 2 : 1; }
static bool no_emoji(int c) { (void)c; return false; }
static int ptr2cells(const char *p) { return (uint8_t)*p >= 128 ? utf_ptr2cells(p) : g_chartab[(uint8_t)*p] & 7; }
static StrCharInfo utf_ptr2StrCharInfo(char *p) {
 int first=(uint8_t)*p, len=utf8len_tab[first];
 int value=first < 128 ? first : utf_ptr2CharInfo_impl((const uint8_t *)p,len);
 return (StrCharInfo){.ptr=p,.chr={.value=value,.len=value < 0 ? 1 : len}};
}
static StrCharInfo utfc_next(StrCharInfo cur) {
 char *p=cur.ptr+cur.chr.len;
 return (uint8_t)*p < 128 ? utf_ptr2StrCharInfo(p) : utfc_next_impl(cur);
}
'''
plines = (src / 'plines.c').read_text()
body += function(plines, 'static bool in_win_border(')
body += function(plines, 'static inline CharSize charsize_fast_impl(')
body += function(plines, 'int linesize_fast(')
# Width branches retain their actual C decoding and variation-selector rules.
body += "static bool p_emoji;\n"
body += function(mb, 'static bool prop_is_emojilike(')
body += "static int char2cells(int c) { return g_chartab[(uint8_t)c] & 7; }\n"
body += "static int utf_char2cells(int c) { return c % 7 == 0 ? 1 : c % 5 + 1; }\n"
body += "static bool emoji_like(int c) { return prop_is_emojilike(utf8proc_get_property(c)); }\n"
body += function(mb, 'int utf_ptr2cells(const char *p_in)').replace('int utf_ptr2cells(', 'int c_utf_ptr2cells(')
body += function(mb, 'int utf_ptr2cells_len(const char *p, int size)').replace('int utf_ptr2cells_len(', 'int c_utf_ptr2cells_len(')
body += "extern int reovim_utf_ptr2cells(const char *, bool, int (*)(int), int (*)(int), bool (*)(int));\n"
body += "extern int reovim_utf_ptr2cells_len(const char *, int, bool, int (*)(int), int (*)(int), bool (*)(int));\n"
# Exercise the ASCII fast-path routers as well as the Rust direct exports.
body += r'''
static schar_T bridge_utfc_ptr2schar(const char *p, int *firstc) {
  if ((uint8_t)*p < 0x80 && (*p == NUL || (uint8_t)p[1] < 0x80)) {
    *firstc = (uint8_t)*p;
    schar_T cell = 0;
    memcpy(&cell, p, 1);
    return cell;
  }
  return reovim_utfc_ptr2schar_direct(p, firstc, utf_iscomposing_first, utf8proc_grapheme_break_stateful, p_arshape && !p_tbidi, schar_from_buf);
}
static schar_T bridge_utfc_ptrlen2schar(const char *p, int len, int *firstc) {
  if (len == 1 && (uint8_t)*p < 0x80) {
    *firstc = (uint8_t)*p;
    schar_T cell = 0;
    memcpy(&cell, p, 1);
    return cell;
  }
  return reovim_utfc_ptrlen2schar_direct(p, len, firstc, utf_iscomposing_first, utf8proc_grapheme_break_stateful, p_arshape && !p_tbidi, schar_from_buf);
}
static schar_T bridge_utfc_decode(const char *p, int *len, int *firstc) {
  if ((uint8_t)*p < 0x80 && (*p == NUL || (uint8_t)p[1] < 0x80)) {
    *len = *p != NUL;
    *firstc = (uint8_t)*p;
    schar_T cell = 0;
    memcpy(&cell, p, 1);
    return cell;
  }
  return reovim_utfc_decode_direct(p, len, firstc, utf_iscomposing_first, utf8proc_grapheme_break_stateful, p_arshape && !p_tbidi, schar_from_buf);
}
'''
(out/'render_abi.c').write_text(header + body + (root / ('tests/render_kernel_bench.c' if args.benchmark else 'tests/render_abi.c')).read_text())
flags=shlex.split(subprocess.check_output(['pkg-config','--cflags','--libs','libutf8proc'],text=True))
subprocess.run(['cargo','build','--release','--offline','--locked'],cwd=root,check=True)
# Production libreovim_core.a no longer exports these 20 internal render/highlight symbols;
# build a test-only Rust shim staticlib that calls reovim_core::{render,highlight} directly.
shim_src = out / 'render_shim.rs'
shim_lib = out / 'librender_shim.a'
shim_src.write_text(r'''
#![allow(clippy::missing_safety_doc)]
use reovim_core::grapheme::Break;
use reovim_core::highlight::{self as hl, HlAttrs};
use reovim_core::render::{self as rn, LineOptions, StrCharInfo};

type ComposeCodes = unsafe extern "C" fn(i32, i32, *mut i32) -> bool;
type FirstCompose = unsafe extern "C" fn(i32) -> bool;
type Store = unsafe extern "C" fn(*const u8, usize) -> u32;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utfc_ptr2schar(p: *const u8, firstc: *mut i32, first_compose: FirstCompose, compose: ComposeCodes, store: Store) -> u32 {
    unsafe { rn::reovim_utfc_ptr2schar(p, firstc, first_compose, compose, store) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utfc_ptr2schar_direct(p: *const u8, firstc: *mut i32, first_compose: FirstCompose, breaks: Break, arabic: bool, store: Store) -> u32 {
    unsafe { rn::reovim_utfc_ptr2schar_direct(p, firstc, first_compose, breaks, arabic, store) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utfc_decode(p: *const u8, length: *mut i32, firstc: *mut i32, first_compose: FirstCompose, compose: ComposeCodes, store: Store) -> u32 {
    unsafe { rn::reovim_utfc_decode(p, length, firstc, first_compose, compose, store) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utfc_decode_direct(p: *const u8, length: *mut i32, firstc: *mut i32, first_compose: FirstCompose, breaks: Break, arabic: bool, store: Store) -> u32 {
    unsafe { rn::reovim_utfc_decode_direct(p, length, firstc, first_compose, breaks, arabic, store) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utfc_ptrlen2schar(p: *const u8, len: i32, firstc: *mut i32, first_compose: FirstCompose, compose: ComposeCodes, store: Store) -> u32 {
    unsafe { rn::reovim_utfc_ptrlen2schar(p, len, firstc, first_compose, compose, store) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utfc_ptrlen2schar_direct(p: *const u8, len: i32, firstc: *mut i32, first_compose: FirstCompose, breaks: Break, arabic: bool, store: Store) -> u32 {
    unsafe { rn::reovim_utfc_ptrlen2schar_direct(p, len, firstc, first_compose, breaks, arabic, store) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utfc_next_impl(cur: StrCharInfo, compose: ComposeCodes) -> StrCharInfo {
    unsafe { rn::reovim_utfc_next_impl(cur, compose) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utfc_next_direct(cur: StrCharInfo, breaks: Break, arabic: bool) -> StrCharInfo {
    unsafe { rn::reovim_utfc_next_direct(cur, breaks, arabic) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tabstop_padding(col: i32, ts: i64, vts: *const i32) -> i32 {
    unsafe { rn::reovim_tabstop_padding(col, ts, vts) }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_in_win_border(vcol: i32, width1: i32, width2: i32) -> bool {
    rn::reovim_in_win_border(vcol, width1, width2)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_linesize_fast(line: *mut u8, start: i32, limit: i32, options: *const LineOptions, width: unsafe extern "C" fn(i32) -> i32, compose: ComposeCodes, emoji_like: FirstCompose) -> i32 {
    unsafe { rn::reovim_linesize_fast(line, start, limit, options, width, compose, emoji_like) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_ptr2cells(p: *const u8, emoji: bool, ascii_width: unsafe extern "C" fn(i32) -> i32, char_width: unsafe extern "C" fn(i32) -> i32, emoji_like: unsafe extern "C" fn(i32) -> bool) -> i32 {
    unsafe { rn::reovim_utf_ptr2cells(p, emoji, ascii_width, char_width, emoji_like) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_ptr2cells_len(p: *const u8, size: i32, emoji: bool, ascii_width: unsafe extern "C" fn(i32) -> i32, char_width: unsafe extern "C" fn(i32) -> i32, emoji_like: unsafe extern "C" fn(i32) -> bool) -> i32 {
    unsafe { rn::reovim_utf_ptr2cells_len(p, size, emoji, ascii_width, char_width, emoji_like) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hl_combine(low: *const HlAttrs, high: *const HlAttrs, out: *mut HlAttrs) {
    unsafe { hl::reovim_hl_combine(&*low, &*high, &mut *out) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hl_force_colors(attrs: *mut HlAttrs, normal_fg: i32, normal_bg: i32, normal_sp: i32, dark: bool) {
    unsafe { hl::reovim_hl_force_colors(&mut *attrs, normal_fg, normal_bg, normal_sp, dark) }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_rgb_blend(ratio: i32, back: i32, front: i32) -> i32 {
    hl::reovim_rgb_blend(ratio, back, front)
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_rgb2cterm(rgb: i32) -> i32 {
    hl::reovim_rgb2cterm(rgb)
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_cterm2rgb(nr: i32) -> i32 {
    hl::reovim_cterm2rgb(nr)
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_cterm_blend(ratio: i32, back: i16, front: i16) -> i32 {
    hl::reovim_cterm_blend(ratio, back, front)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hl_blend(back_raw: *const HlAttrs, front_raw: *const HlAttrs, back: *const HlAttrs, front: *const HlAttrs, through: bool, out: *mut HlAttrs) {
    unsafe { hl::reovim_hl_blend(&*back_raw, &*front_raw, &*back, &*front, through, &mut *out) }
}
''')
subprocess.run([
    'rustc', '--crate-type=staticlib', '--edition=2024', '-O',
    str(shim_src),
    '--extern', f'reovim_core={root}/target/release/libreovim_core.rlib',
    "-L", f"dependency={root}/target/release/deps", *[a for d in (root / "target/release/build").glob("*/*/out") for a in ("-L", f"dependency={d}")],
    '-o', str(shim_lib),
], check=True)
subprocess.run(['cc', *(['-O3'] if args.benchmark else ['-O1','-g','-fsanitize=address,undefined']),str(out/'render_abi.c'),str(shim_lib), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),*flags,'-o',str(out/'render_abi')],check=True)
subprocess.run([str(out/'render_abi')],check=True)
