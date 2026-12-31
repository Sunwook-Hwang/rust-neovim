# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Exercise actual original C bodies and Rust production bridges, including guard pages."""
import sys
from pathlib import Path
import json, re, subprocess
root = Path(__file__).resolve().parents[1]
out = root/'build/abi'; out.mkdir(parents=True, exist_ok=True)
ports = json.loads((root/'docs/porting.json').read_text())['batches'][0]['functions']
selected = ports[:45] + [e for e in ports[45:] if e['function'] in
    ('vim_str2nr', 'format_typeof', 'infinity_str', 'get_unsigned_int', 'vim_strnsave_unquoted')]
def function(source, name):
    match = re.search(r'^(?![ \t]*/)[A-Za-z_][^;\n]*\b'+name+r'\([^;]*?\n\{', source, re.M)
    return source[match.start():source.index('\n}\n', match.end())+3]+'\n'
header = r'''
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include <assert.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <math.h>
#include <limits.h>
#include <sys/mman.h>
#include <unistd.h>
#define FUNC_ATTR_CONST
#define FUNC_ATTR_PURE
#define FUNC_ATTR_WARN_UNUSED_RESULT
#define FUNC_ATTR_NONNULL_ARG(...)
#define FUNC_ATTR_NONNULL_ALL
#define FUNC_ATTR_NONNULL_RET
#define FUNC_ATTR_MALLOC
#define NUL 0
#define Ctrl_V 22
#define OK 1
#define FAIL 0
#define MIN(a,b) ((a)<(b)?(a):(b))
#define TOLOWER_ASC(c) (((c)>='A'&&(c)<='Z')?(c)+32:(c))
#define ASCII_ISUPPER(c) ((c)>='A'&&(c)<='Z')
#define ASCII_ISALNUM(c) (ascii_isdigit(c)||((c)>='A'&&(c)<='Z')||((c)>='a'&&(c)<='z'))
#define CT_ID_CHAR 0x20
#define CT_FNAME_CHAR 0x40
#define STR2NR_BIN 1
#define STR2NR_OCT 2
#define STR2NR_HEX 4
#define STR2NR_OOCT 8
#define STR2NR_QUOTE 16
#define STR2NR_FORCE 128
#define VARNUMBER_MAX INT64_MAX
#define VARNUMBER_MIN INT64_MIN
#define UVARNUMBER_MAX UINT64_MAX
#define MAX_ALLOWED_STRING_WIDTH 1048576
static unsigned char g_chartab[256];
typedef int64_t varnumber_T;
typedef uint64_t uvarnumber_T;
static bool ascii_iswhite(int c) { return c==32 || c==9; }
static bool ascii_isdigit(int c) { return c>='0'&&c<='9'; }
static bool ascii_isbdigit(int c) { return c=='0'||c=='1'; }
static bool ascii_isodigit(int c) { return c>='0'&&c<='7'; }
static bool ascii_isxdigit(int c) { return ascii_isdigit(c)||(c>='a'&&c<='f')||(c>='A'&&c<='F'); }
static bool rem_backslash(const char *p) { return p[0]=='\\'&&p[1]!=0&&p[1]!='z'; }
static void *xmalloc(size_t n) { void *p=malloc(n); assert(p); return p; }
static void *xmallocz(size_t n) { void *p=xmalloc(n+1); ((char *)p)[n]=0; return p; }
static int errors;
static void format_overflow_error(const char *p) { (void)p; errors++; }
enum { TYPE_UNKNOWN=-1,TYPE_INT,TYPE_LONGINT,TYPE_LONGLONGINT,TYPE_SIGNEDSIZET,
 TYPE_UNSIGNEDINT,TYPE_UNSIGNEDLONGINT,TYPE_UNSIGNEDLONGLONGINT,TYPE_SIZET,
 TYPE_POINTER,TYPE_PERCENT,TYPE_CHAR,TYPE_STRING,TYPE_FLOAT };
'''
body = '#define REOVIM_ABI_DRIVER\n' + ''.join('#define '+e['function']+' reference_'+e['function']+'\n' for e in selected)
for e in selected:
    name, file = e['function'], e['file']
    body += function((root/'upstream/neovim/src/nvim'/file).read_text(), name)
body += ''.join('#undef '+e['function']+'\n' for e in selected)
bridges = {
    'skipwhite': 'extern char *skipwhite(const char *p); return skipwhite(p);',
    'skipwhite_len': 'extern char *skipwhite_len(const char *p, size_t len); return skipwhite_len(p, len);',
    'skipdigits': 'extern char *skipdigits(const char *q); return skipdigits(q);',
    'skipbin': 'extern const char *skipbin(const char *q); return skipbin(q);',
    'skiphex': 'extern char *skiphex(char *q); return skiphex(q);',
    'skiptodigit': 'extern char *skiptodigit(char *q); return skiptodigit(q);',
    'skiptobin': 'extern const char *skiptobin(const char *q); return skiptobin(q);',
    'skiptohex': 'extern char *skiptohex(char *q); return skiptohex(q);',
    'skiptowhite': 'extern char *skiptowhite(const char *p); return skiptowhite(p);',
    'skiptowhite_esc': 'extern char *reovim_text_skip_escaped(const char *); return reovim_text_skip_escaped(p);',
    'vim_isblankline': 'extern bool reovim_text_blank(const char *); return reovim_text_blank(lbuf);',
    'hex2nr': 'extern int reovim_text_hex(int); return reovim_text_hex(c);',
    'hexhex2nr': 'extern int reovim_text_hexbyte(const char *); return reovim_text_hexbyte(p);',
    'nr2hex': 'extern unsigned reovim_text_nibble(unsigned); return reovim_text_nibble(n);',
    'rl_mirror_ascii': 'extern void reovim_text_reverse(char *, char *); reovim_text_reverse(str, end);',
    'backslash_halve': 'extern void reovim_text_halve(char *, bool (*)(const char *)); reovim_text_halve(p, rem_backslash);',
    'backslash_halve_save': 'extern char *reovim_text_halve_save(const char *, bool (*)(const char *), void *(*)(size_t)); return reovim_text_halve_save(p, rem_backslash, xmalloc);',
    'vim_isIDc': 'extern bool reovim_text_chartab(int, const uint8_t *, unsigned, bool); return reovim_text_chartab(c, g_chartab, CT_ID_CHAR, false);',
    'vim_isfilec': 'extern bool reovim_text_chartab(int, const uint8_t *, unsigned, bool); return reovim_text_chartab(c, g_chartab, CT_FNAME_CHAR, true);',
    'vim_is_fname_char': 'extern bool reovim_text_fname(int, const uint8_t *); return reovim_text_fname(c, g_chartab);',
    'transchar_hex': 'extern size_t reovim_text_hexchar(char *, int); return reovim_text_hexchar(buf, c);',
    'vim_strup': 'extern void vim_strup(char *p); vim_strup(p);',
    'vim_strcpy_up': 'extern void vim_strcpy_up(char *restrict dst, const char *restrict src); vim_strcpy_up(dst, src);',
    'vim_strncpy_up': 'extern void vim_strncpy_up(char *restrict dst, const char *restrict src, size_t n); vim_strncpy_up(dst, src, n);',
    'vim_memcpy_up': 'extern void vim_memcpy_up(char *restrict dst, const char *restrict src, size_t n); vim_memcpy_up(dst, src, n);',
    'has_non_ascii': 'extern bool has_non_ascii(const char *s); return has_non_ascii(s);',
    'has_non_ascii_len': 'extern bool has_non_ascii_len(const char *const s, const size_t len); return has_non_ascii_len(s, len);',
    'vim_strnicmp_asc': 'extern int vim_strnicmp_asc(const char *s1, const char *s2, size_t len); return vim_strnicmp_asc(s1, s2, len);',
    'del_trailing_spaces': 'extern void del_trailing_spaces(char *ptr); del_trailing_spaces(ptr);',
    'xfpclassify': 'extern int reovim_number_class(double, const int *); return reovim_number_class(d, (int[]){FP_NORMAL, FP_SUBNORMAL, FP_ZERO, FP_NAN, FP_INFINITE});',
    'xisinf': 'extern int xisinf(double d); return xisinf(d);',
    'xisnan': 'extern int xisnan(double d); return xisnan(d);',
    'xctz': 'extern int xctz(uint64_t x); return xctz(x);',
    'xpopcount': 'extern unsigned xpopcount(uint64_t x); return xpopcount(x);',
    'vim_append_digit_int': 'extern int vim_append_digit_int(int *value, int digit); return vim_append_digit_int(value, digit);',
    'trim_to_int': 'extern int trim_to_int(int64_t x); return trim_to_int(x);',
    'xstrchrnul': 'extern char *xstrchrnul(const char *str, char c); return xstrchrnul(str, c);',
    'xmemscan': 'extern void *xmemscan(const void *addr, char c, size_t size); return xmemscan(addr, c, size);',
    'memchrsub': 'extern void memchrsub(void *data, char c, char x, size_t len); memchrsub(data, c, x, len);',
    'strchrsub': 'extern void strchrsub(char *str, char c, char x); strchrsub(str, c, x);',
    'memcnt': 'extern size_t memcnt(const void *data, char c, size_t len); return memcnt(data, c, len);',
    'strcnt': 'extern size_t strcnt(const char *str, char c); return strcnt(str, c);',
    'xstpncpy': 'extern char *xstpncpy(char *restrict dst, const char *restrict src, size_t maxlen); return xstpncpy(dst, src, maxlen);',
    'xstrlcpy': 'extern size_t xstrlcpy(char *restrict dst, const char *restrict src, size_t dsize); return xstrlcpy(dst, src, dsize);',
    'xstrlcat': 'extern size_t xstrlcat(char *const dst, const char *const src, const size_t dsize); return xstrlcat(dst, src, dsize);',
    'vim_strnsave_unquoted': 'extern char *reovim_text_unquote(const char *, size_t, void *(*)(size_t)); return reovim_text_unquote(string, length, xmalloc);',
    'format_typeof': 'extern int reovim_text_format_type(const char *); extern const int8_t reovim_format_types[256]; if (*type != \'h\' && *type != \'l\' && *type != \'z\') { return reovim_format_types[(uint8_t)*type]; } return reovim_text_format_type(type);',
    'infinity_str': 'extern const char *reovim_text_infinity(bool, char, int, int); return reovim_text_infinity(positive, fmt_spec, force_sign, space_for_positive);',
    'get_unsigned_int': 'extern int reovim_text_format_uint(const char **, unsigned *, unsigned, bool); int result = reovim_text_format_uint(p, uj, MAX_ALLOWED_STRING_WIDTH, overflow_err); if (result == FAIL) { format_overflow_error(pstart); } return result;',
    'vim_str2nr': 'extern void reovim_text_str2nr(const char *, int *, int *, int, varnumber_T *, uvarnumber_T *, int, bool, bool *); reovim_text_str2nr(start, prep, len, what, nptr, unptr, maxlen, strict, overflow);',
}
for e in selected:
    name, file = e['function'], e['file']
    sig = function((root/'upstream/neovim/src/nvim'/file).read_text(), name).split('\n{', 1)[0].replace(name+'(', 'bridge_'+name+'(', 1)
    body += f'{sig}\n{{\n  {bridges[name]}\n}}\n'
body += ''.join('#define '+e['function']+' reference_'+e['function']+'\n' for e in selected)
(out/'text_abi.c').write_text(header+body+(root/'tests/text_abi.c').read_text())
subprocess.run(['cargo','build','--release','--offline','--locked'],cwd=root,check=True)
# Production libreovim_core.a no longer exports these 27 internal text.rs symbols;
# build a test-only Rust shim staticlib that calls reovim_core::text directly.
shim_src = out / 'text_shim.rs'
shim_lib = out / 'libtext_shim.a'
shim_src.write_text(r'''
#![allow(clippy::missing_safety_doc)]
use reovim_core::text::{self as t, Alloc};
use std::ffi::c_char;
type RemoveSlash = unsafe extern "C" fn(*const u8) -> bool;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_skip_escaped(p: *const u8) -> *mut u8 { unsafe { t::reovim_text_skip_escaped(p) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_blank(p: *const u8) -> bool { unsafe { t::reovim_text_blank(p) } }
#[unsafe(no_mangle)]
pub extern "C" fn reovim_text_hex(c: i32) -> i32 { t::reovim_text_hex(c) }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_hexbyte(p: *const u8) -> i32 { unsafe { t::reovim_text_hexbyte(p) } }
#[unsafe(no_mangle)]
pub extern "C" fn reovim_text_nibble(n: u32) -> u32 { t::reovim_text_nibble(n) }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_reverse(p: *mut u8, end: *mut u8) { unsafe { t::reovim_text_reverse(p, end) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_halve(p: *mut u8, remove: RemoveSlash) { unsafe { t::reovim_text_halve(p, remove) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_halve_save(p: *const u8, remove: RemoveSlash, alloc: Alloc) -> *mut u8 { unsafe { t::reovim_text_halve_save(p, remove, alloc) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_chartab(c: i32, table: *const u8, mask: u32, multi: bool) -> bool { unsafe { t::reovim_text_chartab(c, table, mask, multi) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_fname(c: i32, table: *const u8) -> bool { unsafe { t::reovim_text_fname(c, table) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_hexchar(out: *mut u8, c: i32) -> usize { unsafe { t::reovim_text_hexchar(out, c) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_number_class(d: f64, kinds: *const i32) -> i32 { unsafe { t::reovim_number_class(d, kinds) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_str2nr(p: *const u8, prep: *mut i32, len: *mut i32, what: i32, nptr: *mut i64, unptr: *mut u64, max: i32, strict: bool, overflow: *mut bool) {
    unsafe { t::reovim_text_str2nr(p, prep, len, what, nptr, unptr, max, strict, overflow) }
}
#[unsafe(export_name = "skipbin")]
pub unsafe extern "C" fn entry_skipbin(p: *const u8) -> *mut u8 { unsafe { t::entry_skipbin(p) } }
#[unsafe(export_name = "skiphex")]
pub unsafe extern "C" fn entry_skiphex(p: *const u8) -> *mut u8 { unsafe { t::entry_skiphex(p) } }
#[unsafe(export_name = "skiptodigit")]
pub unsafe extern "C" fn entry_skiptodigit(p: *const u8) -> *mut u8 { unsafe { t::entry_skiptodigit(p) } }
#[unsafe(export_name = "skiptobin")]
pub unsafe extern "C" fn entry_skiptobin(p: *const u8) -> *mut u8 { unsafe { t::entry_skiptobin(p) } }
#[unsafe(export_name = "skiptohex")]
pub unsafe extern "C" fn entry_skiptohex(p: *const u8) -> *mut u8 { unsafe { t::entry_skiptohex(p) } }
#[unsafe(export_name = "xisinf")]
pub unsafe extern "C" fn entry_xisinf(d: f64) -> i32 { unsafe { t::entry_xisinf(d) } }
#[unsafe(export_name = "xisnan")]
pub unsafe extern "C" fn entry_xisnan(d: f64) -> i32 { unsafe { t::entry_xisnan(d) } }
#[unsafe(export_name = "xpopcount")]
pub unsafe extern "C" fn entry_xpopcount(x: u64) -> u32 { unsafe { t::entry_xpopcount(x) } }
#[unsafe(export_name = "vim_append_digit_int")]
pub unsafe extern "C" fn entry_vim_append_digit_int(value: *mut i32, digit: i32) -> i32 { unsafe { t::entry_vim_append_digit_int(value, digit) } }
#[unsafe(export_name = "trim_to_int")]
pub unsafe extern "C" fn entry_trim_to_int(x: i64) -> i32 { unsafe { t::entry_trim_to_int(x) } }
#[unsafe(export_name = "xmemscan")]
pub unsafe extern "C" fn entry_xmemscan(p: *const u8, c: c_char, n: usize) -> *mut u8 { unsafe { t::entry_xmemscan(p, c, n) } }
#[unsafe(export_name = "memcnt")]
pub unsafe extern "C" fn entry_memcnt(p: *const u8, c: c_char, n: usize) -> usize { unsafe { t::entry_memcnt(p, c, n) } }
#[unsafe(export_name = "strcnt")]
pub unsafe extern "C" fn entry_strcnt(p: *const u8, c: c_char) -> usize { unsafe { t::entry_strcnt(p, c) } }
#[unsafe(export_name = "skipwhite_len")]
pub unsafe extern "C" fn entry_skipwhite_len(p: *const u8, n: usize) -> *mut u8 { unsafe { t::entry_skipwhite_len(p, n) } }
#[unsafe(export_name = "memchrsub")]
pub unsafe extern "C" fn entry_memchrsub(p: *mut u8, c: c_char, x: c_char, n: usize) { unsafe { t::entry_memchrsub(p, c, x, n) } }
#[unsafe(export_name = "strchrsub")]
pub unsafe extern "C" fn entry_strchrsub(p: *mut u8, c: c_char, x: c_char) { unsafe { t::entry_strchrsub(p, c, x) } }
#[unsafe(export_name = "xstpncpy")]
pub unsafe extern "C" fn entry_xstpncpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 { unsafe { t::entry_xstpncpy(dst, src, n) } }
#[unsafe(export_name = "has_non_ascii")]
pub unsafe extern "C" fn entry_has_non_ascii(p: *const u8) -> bool { unsafe { reovim_core::text_unicode::entry_has_non_ascii(p) } }
#[unsafe(export_name = "has_non_ascii_len")]
pub unsafe extern "C" fn entry_has_non_ascii_len(p: *const u8, n: usize) -> bool { unsafe { reovim_core::text_unicode::entry_has_non_ascii_len(p, n) } }
#[unsafe(export_name = "vim_strnicmp_asc")]
pub unsafe extern "C" fn entry_vim_strnicmp_asc(a: *const u8, b: *const u8, n: usize) -> i32 { unsafe { reovim_core::text_unicode::entry_vim_strnicmp_asc(a, b, n) } }
#[unsafe(export_name = "del_trailing_spaces")]
pub unsafe extern "C" fn entry_del_trailing_spaces(p: *mut u8) { unsafe { reovim_core::text_unicode::entry_del_trailing_spaces(p) } }
#[unsafe(export_name = "vim_strup")]
pub unsafe extern "C" fn entry_vim_strup(p: *mut u8) { unsafe { reovim_core::text_unicode::entry_vim_strup(p) } }
#[unsafe(export_name = "vim_strcpy_up")]
pub unsafe extern "C" fn entry_vim_strcpy_up(dst: *mut u8, src: *const u8) { unsafe { reovim_core::text_unicode::entry_vim_strcpy_up(dst, src) } }
#[unsafe(export_name = "vim_strncpy_up")]
pub unsafe extern "C" fn entry_vim_strncpy_up(dst: *mut u8, src: *const u8, n: usize) { unsafe { reovim_core::text_unicode::entry_vim_strncpy_up(dst, src, n) } }
#[unsafe(export_name = "vim_memcpy_up")]
pub unsafe extern "C" fn entry_vim_memcpy_up(dst: *mut u8, src: *const u8, n: usize) { unsafe { reovim_core::text_unicode::entry_vim_memcpy_up(dst, src, n) } }
''')
subprocess.run([
    'rustc', '--crate-type=staticlib', '--edition=2024', '-O',
    str(shim_src),
    '--extern', f'reovim_core={root}/target/release/libreovim_core.rlib',
    "-L", f"dependency={root}/target/release/deps", *[a for d in (root / "target/release/build").glob("*/*/out") for a in ("-L", f"dependency={d}")],
    '-o', str(shim_lib),
], check=True)
subprocess.run(['cc','-O1','-g','-Werror=return-type','-fsanitize=address,undefined',str(out/'text_abi.c'),str(shim_lib), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),'-o',str(out/'text_abi')],check=True)
subprocess.run([str(out/'text_abi')],check=True)
