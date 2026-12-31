"""The HashHost / RegexHost / ArabicHost / IndentHost callback structs stay gone.

Their fields were collapsed first (phase 4), then e6ceb58e removed the empty structs and the
host parameters, so the state lives in the callee and nothing is passed. Static checks that:
- no crate defines one of the four host types or `HashDebug`, and no function takes one;
- hashtab.rs has no C table left, only how nvim's tables probe and grow;
- the regex engine takes the window offsets from the typed `win` fields;
- the C fixture headers and `tests/regex_kernels.py` pass no host fields either.
"""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'crates/core/src'
HEADERS = ROOT / 'tests/retired_headers/nvim'


hashtab_path = SRC / 'hashtab.rs'
if not hashtab_path.is_file():
    hashtab_path = ROOT / 'crates/base/src/hashtab.rs'
hashtab = hashtab_path.read_text()
regex = (ROOT / 'crates/text/src/regex_engine/mod.rs').read_text()
rust = '\n'.join(p.read_text() for p in (ROOT / 'crates').rglob('*.rs'))

assert 'HashDebug' not in rust, 'HashDebug still referenced'
for name in ('HashHost', 'RegexHost', 'ArabicHost', 'IndentHost'):
    assert not re.search(rf'\b{name}\b', rust), f'{name} is back: the kernels take no host'
assert 'unsafe' not in hashtab and 'struct HashTable' not in rust, 'the C table is back: tables are in table.rs and key_table.rs'
assert 'hash_dup_unused' not in rust
for gone in ('h.calloc', 'h.free', 'h.duplicate', 'h.debug', '.debug.is_null()'):
    assert gone not in hashtab, gone
header = (HEADERS / 'reovim_hashtab_defs.h').read_text()
assert 'ReovimHashDebug' not in header and 'calloc' not in header and 'const char *removed;' not in header

for field in ('CURSOR', 'BUFFER'):
    assert f'const WINDOW_{field}: usize' not in regex, 'a window is read through its named fields'
assert not re.search(r'\)\)?\.window_(cursor|buffer)\b(?!\()', rust), 'field access left'

shaping = (HEADERS / 'reovim_shaping_indent_defs.h').read_text()
for gone in ('strtol', 'atoi', 'void *table', 'size_t len', 'enabled', 'message', 'tabstop'):
    assert gone not in shaping, gone
kernels = (ROOT / 'tests/regex_kernels.py').read_text()
assert 'arabic_host={0}' in kernels
assert 'indent_host={0}' in kernels
assert 'native_strtol' not in rust

print('regex/hashtab host p4: all 4 host types absent')
