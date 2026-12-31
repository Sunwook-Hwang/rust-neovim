# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare byte decoding with the checked-out upstream C implementation."""
import sys
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
out = root / 'build/abi'
out.mkdir(parents=True, exist_ok=True)
source = (root / 'upstream/neovim/src/nvim/mbyte.c').read_text()
a = source.index('const uint8_t utf8len_tab[]')
b = source.index('\n};', a) + 3
header = '''
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define FUNC_ATTR_PURE
#define FUNC_ATTR_WARN_UNUSED_RESULT
#define FUNC_ATTR_NONNULL_ALL
#define EXPECT(value, expected) (value)
#define NUL 0
extern int reovim_utf_ptr2char(const char *);
extern int32_t reovim_utf_ptr2char_info(const uint8_t *, uintptr_t);
extern int reovim_utf_ptr2len(const char *);
extern int reovim_utf_ptr2len_len(const char *, int);
'''
body = source[a:b] + '\n'
for signature in ('int utf_ptr2char(', 'int32_t utf_ptr2CharInfo_impl(',
                  'int utf_ptr2len(', 'int utf_ptr2len_len('):
    start = source.index(signature)
    end = source.index('\n}\n', start) + 3
    body += source[start:end] + '\n'
(out / 'utf8_abi.c').write_text(header + body + (root / 'tests/utf8_abi.c').read_text())
subprocess.run(['cargo', 'build', '--offline', '--locked', '--release'], cwd=root, check=True)
shim_src = out / 'utf8_shim.rs'
shim_lib = out / 'libutf8_shim.a'
shim_src.write_text(r'''
#![allow(clippy::missing_safety_doc)]
use core::ffi::c_int;
use reovim_core::utf8;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_ptr2char(p: *const u8) -> c_int {
    let first = unsafe { *p };
    let lead = utf8::lead_length(first);
    let mut buf = [first, 0, 0, 0, 0, 0];
    let mut n = 1;
    while n < lead {
        let b = unsafe { *p.add(n) };
        if b & 0xc0 != 0x80 {
            break;
        }
        buf[n] = b;
        n += 1;
    }
    utf8::decode_with_length_slice(&buf[..n]).1
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_ptr2char_info(p: *const u8, len: usize) -> i32 {
    unsafe { utf8::reovim_utf_ptr2char_info(p, len) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_ptr2len(p: *const u8) -> c_int {
    let first = unsafe { *p };
    if first < 0x80 {
        return i32::from(first != 0);
    }
    let lead = utf8::lead_length(first);
    let mut buf = [first, 0, 0, 0, 0, 0];
    for (i, slot) in buf.iter_mut().enumerate().take(lead).skip(1) {
        let b = unsafe { *p.add(i) };
        if b & 0xc0 != 0x80 {
            return 1;
        }
        *slot = b;
    }
    utf8::byte_length_slice(&buf[..lead]) as c_int
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_ptr2len_len(p: *const u8, size: c_int) -> c_int {
    unsafe { utf8::reovim_utf_ptr2len_len(p, size) }
}
''')
subprocess.run([
    'rustc', '--crate-type=staticlib', '--edition=2024', '-O',
    str(shim_src),
    '--extern', f'reovim_core={root}/target/release/libreovim_core.rlib',
    "-L", f"dependency={root}/target/release/deps", *[a for d in (root / "target/release/build").glob("*/*/out") for a in ("-L", f"dependency={d}")],
    '-o', str(shim_lib),
], check=True)
subprocess.run(['cc', '-O1', '-g', '-fsanitize=address,undefined', str(out / 'utf8_abi.c'),
                str(shim_lib), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []), '-o', str(out / 'utf8_abi')], check=True)
subprocess.run([str(out / 'utf8_abi')], check=True)
