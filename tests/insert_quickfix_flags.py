# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Insert-mode <CR> dispatches .cc and .ll with the flags of do_cmdline_cmd()."""
import re
from pathlib import Path

root = Path(__file__).resolve().parents[1]
source = root / 'upstream/neovim/src/nvim'
wrapper = (source / 'ex_docmd.c').read_text().split('int do_cmdline_cmd(const char *cmd)', 1)[1].split('\n}', 1)[0]
expected_names = set(re.search(r'return do_cmdline\([^;]*, ([A-Z_| ]+)\);', wrapper)[1].replace(' ', '').split('|'))
flag_defs = dict(re.findall(r'\b(DOCMD_[A-Z_]+)\s*=\s*(0x[0-9a-fA-F]+|\d+)', (source / 'ex_docmd.h').read_text()))
expected_mask = 0
for name in expected_names:
    expected_mask |= int(flag_defs[name], 0)
# Batch 24 z1: the `DispatchHost.quickfix_flags` field became the `QUICKFIX_FLAGS` constant.
dispatch = (root / 'crates/edit/src/input/edit/dispatch.rs').read_text()
actual_mask = int(re.search(r'\bconst QUICKFIX_FLAGS\s*:\s*i32\s*=\s*(\d+)', dispatch)[1], 0)
assert actual_mask == expected_mask, (actual_mask, expected_mask, expected_names)
