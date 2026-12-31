# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare the linked Rust ABI against the pinned upstream C implementation."""
import sys
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
out = root / "build" / "abi"
out.mkdir(parents=True, exist_ok=True)
source = (root / "upstream/neovim/src/nvim/hashtab.c").read_text()
original = source[source.index("#define HASH_CYCLE_BODY"):source.index("#undef HASH_CYCLE_BODY")]
header = """
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#define NUL 0
#define FUNC_ATTR_PURE
#define FUNC_ATTR_WARN_UNUSED_RESULT
"""
header += (root / "upstream/neovim/src/nvim/hashtab_defs.h").read_text().replace("#pragma once", "")
header += "\nchar hash_removed;\n#define HI_KEY_REMOVED (&hash_removed)\n"
header += next(line for line in source.splitlines() if line.startswith('#define PERTURB_SHIFT')) + '\n'
lookup_start = source.index("hashitem_T *hash_lookup(")
lookup_end = source.index("/// Print the efficiency", lookup_start)
original += source[lookup_start:lookup_end]
find_start = source.index("hashitem_T *hash_find(")
find_end = source.index('/// Like hash_find(), but caller computes', find_start)
original += source[find_start:find_end]
init_start = source.index('void hash_init(')
init_end = source.index('/// Free the array', init_start)
original += source[init_start:init_end]
state_start = source.index('void hash_add_item(')
state_end = source.index('/// Resize hashtable', state_start)
original += source[state_start:state_end]
header += '#define CLEAR_POINTER(p) memset((p), 0, sizeof(*(p)))\n'
header += 'static void hash_may_resize(hashtab_T *ht, size_t minitems) { (void)ht; (void)minitems; }\n'
driver = r"""
extern size_t reovim_hash_hash(const unsigned char *);
extern size_t reovim_hash_hash_len(const unsigned char *, size_t);
int main(void) {
  unsigned char key[258];
  uint32_t random = 123456789;
  size_t checks = 0;
  for (size_t trial = 0; trial < 100000; trial++) {
    size_t len = trial % 257;
    for (size_t i = 0; i < len; i++) {
      random = random * 1664525u + 1013904223u;
      key[i] = (unsigned char)(random >> 24);
    }
    key[len] = 0;
    if (hash_hash((const char *)key) != reovim_hash_hash(key)
        || hash_hash_len((const char *)key, len) != reovim_hash_hash_len(key, len)) {
      fprintf(stderr, "Hash mismatch at trial %zu\n", trial);
      return 1;
    }
    checks += 2;
  }
  if (reovim_hash_hash_len(NULL, 0) != 0) return 1;
  printf("%zu C/Rust ABI comparisons passed\n", checks);
  return 0;
}
"""
(out / "hash_abi.c").write_text(header + original + driver)
subprocess.run(["cargo", "build", "--offline", "--locked", "--release"], cwd=root, check=True)
shim_src = out / "hash_shim.rs"
shim_lib = out / "libhash_shim.a"
shim_src.write_text(r'''
#![allow(clippy::missing_safety_doc)]
use reovim_core::hashtab::{self as h, HashItem, HashTable};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_init(table: *mut HashTable) { unsafe { h::reovim_hash_init(table) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_add_item(table: *mut HashTable, item: *mut HashItem, key: *const u8, hash: usize) {
    unsafe { h::reovim_hash_add_item(table, item, key, hash) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_remove(table: *mut HashTable, item: *mut HashItem, removed: *const u8) {
    unsafe { h::reovim_hash_remove(table, item, removed) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_lock(table: *mut HashTable) { unsafe { h::reovim_hash_lock(table) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_unlock(table: *mut HashTable) { unsafe { h::reovim_hash_unlock(table) } }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_lookup(array: *mut HashItem, mask: usize, key: *const u8, len: usize, hash: usize, removed: *const u8) -> *mut HashItem {
    unsafe { h::reovim_hash_lookup(array, mask, key, len, hash, removed) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_find(array: *mut HashItem, mask: usize, key: *const u8, removed: *const u8) -> *mut HashItem {
    unsafe { h::reovim_hash_find(array, mask, key, removed) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_find_len(array: *mut HashItem, mask: usize, key: *const u8, len: usize, removed: *const u8) -> *mut HashItem {
    unsafe { h::reovim_hash_find_len(array, mask, key, len, removed) }
}
''')
subprocess.run([
    "rustc", "--crate-type=staticlib", "--edition=2024", "-O",
    str(shim_src),
    "--extern", f"reovim_core={root}/target/release/libreovim_core.rlib",
    "-L", f"dependency={root}/target/release/deps", *[a for d in (root / "target/release/build").glob("*/*/out") for a in ("-L", f"dependency={d}")],
    "-o", str(shim_lib),
], check=True)
subprocess.run(["cc", "-O3", str(out / "hash_abi.c"),
                str(shim_lib), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                "-o", str(out / "hash_abi")], check=True)
subprocess.run([str(out / "hash_abi")], check=True)
(out / "hashtab_abi.c").write_text(header + original + (root / "tests/hashtab_abi.c").read_text())
subprocess.run(["cc", "-O1", "-g", "-fsanitize=address,undefined",
                str(out / "hashtab_abi.c"), str(shim_lib), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                "-o", str(out / "hashtab_abi")], check=True)
subprocess.run([str(out / "hashtab_abi")], check=True)
