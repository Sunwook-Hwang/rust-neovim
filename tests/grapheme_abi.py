# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare first-cluster traversal and composing callback order with upstream C."""
import sys
from pathlib import Path
import shlex
import subprocess

root = Path(__file__).resolve().parents[1]
out = root / 'build/abi'
out.mkdir(parents=True, exist_ok=True)
source = (root / 'upstream/neovim/src/nvim/mbyte.c').read_text()
arabic = (root / 'upstream/neovim/src/nvim/arabic.c').read_text()
def function(text, signature):
    start = text.index(signature)
    return text[start:text.index('\n}\n', start) + 3]

a = source.index('const uint8_t utf8len_tab[]'); b = source.index('\n};', a) + 3
enum_a = arabic.index('enum {'); enum_b = arabic.index('\n};', enum_a) + 3
header = '''
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <utf8proc.h>
#define FUNC_ATTR_PURE
#define FUNC_ATTR_WARN_UNUSED_RESULT
#define FUNC_ATTR_NONNULL_ALL
#define FUNC_ATTR_NONNULL_ARG(...)
#define EXPECT(value, expected) (value)
#define NUL 0
#define GRAPHEME_STATE_INIT 0
typedef utf8proc_int32_t GraphemeState;
static bool p_arshape = true, p_tbidi = false;
static const char *trace_base;
static uint64_t trace_hash, trace_calls;
extern int reovim_cluster_len(const char *, int, bool, bool (*)(int,int,GraphemeState *), bool);
extern bool reovim_arabic_maycombine(int,bool);
extern bool reovim_arabic_combine(int,int,bool);
extern bool reovim_iscomposing(int,int,GraphemeState *,bool (*)(int,int,GraphemeState *),bool);
extern bool reovim_composinglike(const char *,const char *,GraphemeState *,bool (*)(int,int,GraphemeState *),bool);
extern int reovim_utfc_ptr2len(const char *, bool (*)(const char *, const char *, GraphemeState *));
extern int reovim_utfc_ptr2len_len(const char *, int, bool (*)(const char *, const char *, GraphemeState *));
'''
body = source[a:b] + '\n' + arabic[enum_a:enum_b] + '\n'
for signature in ('bool arabic_maycombine(', 'bool arabic_combine('):
    body += 'static ' + function(arabic, signature) + '\n'
for signature in ('int utf_ptr2char(', 'int utf_ptr2len(', 'int utf_ptr2len_len('):
    body += function(source, signature) + '\n'
body += function(source, 'bool utf_iscomposing(') + '\n'
body += function(source, 'bool utf_composinglike(').replace('utf_composinglike(', 'real_composinglike(', 1)
body += '''
static bool utf_composinglike(const char *first, const char *next, GraphemeState *state) {
  trace_hash = trace_hash * 101 + (uint64_t)(first - trace_base);
  trace_hash = trace_hash * 101 + (uint64_t)(next - trace_base);
  trace_hash = trace_hash * 101 + (uint32_t)*state;
  bool result = real_composinglike(first, next, state);
  trace_hash = trace_hash * 101 + (uint32_t)*state;
  trace_hash = trace_hash * 101 + result;
  trace_calls++;
  return result;
}
'''
for signature in ('int utfc_ptr2len(', 'int utfc_ptr2len_len('):
    body += function(source, signature) + '\n'
(out / 'grapheme_abi.c').write_text(header + body + (root / 'tests/grapheme_abi.c').read_text())
flags = shlex.split(subprocess.check_output(['pkg-config', '--cflags', '--libs', 'libutf8proc'], text=True))
subprocess.run(['cargo', 'build', '--offline', '--locked', '--release'], cwd=root, check=True)
shim_src = out / 'grapheme_shim.rs'
shim_lib = out / 'libgrapheme_shim.a'
shim_src.write_text(r'''
#![allow(clippy::missing_safety_doc)]
use core::ffi::c_int;
use reovim_core::grapheme::{self, Break};
type Compose = unsafe extern "C" fn(*const u8, *const u8, *mut i32) -> bool;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utfc_ptr2len(p: *const u8, compose: Compose) -> c_int {
    unsafe { grapheme::reovim_utfc_ptr2len(p, compose) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utfc_ptr2len_len(p: *const u8, size: c_int, compose: Compose) -> c_int {
    unsafe { grapheme::reovim_utfc_ptr2len_len(p, size, compose) }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_arabic_maycombine(two: i32, arabic: bool) -> bool {
    grapheme::reovim_arabic_maycombine(two, arabic)
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_arabic_combine(one: i32, two: i32, arabic: bool) -> bool {
    grapheme::reovim_arabic_combine(one, two, arabic)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_iscomposing(first: i32, second: i32, state: *mut i32, breaks: Break, arabic: bool) -> bool {
    unsafe { grapheme::reovim_iscomposing(first, second, state, breaks, arabic) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_composinglike(first: *const u8, second: *const u8, state: *mut i32, breaks: Break, arabic: bool) -> bool {
    unsafe { grapheme::reovim_composinglike(first, second, state, breaks, arabic) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cluster_len(p: *const u8, size: i32, bounded: bool, breaks: Break, arabic: bool) -> i32 {
    unsafe { grapheme::reovim_cluster_len(p, size, bounded, breaks, arabic) }
}
''')
subprocess.run([
    'rustc', '--crate-type=staticlib', '--edition=2024', '-O',
    str(shim_src),
    '--extern', f'reovim_core={root}/target/release/libreovim_core.rlib',
    "-L", f"dependency={root}/target/release/deps", *[a for d in (root / "target/release/build").glob("*/*/out") for a in ("-L", f"dependency={d}")],
    '-o', str(shim_lib),
], check=True)
subprocess.run(['cc', '-O1', '-g', '-fsanitize=address,undefined', str(out / 'grapheme_abi.c'),
                str(shim_lib), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []), *flags, '-o', str(out / 'grapheme_abi')], check=True)
subprocess.run([str(out / 'grapheme_abi')], check=True)
