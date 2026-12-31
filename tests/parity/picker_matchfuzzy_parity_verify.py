#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.fn.matchfuzzy() with dict items, `key` and `limit`: exact result order, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

ITEMS = [
    "x [global] <Plug>(MatchitVisualTextObject)  <Plug>(MatchitVisualMultiBackward)o<Plug>(MatchitVisualMultiForward)",
    "n [global] <leader>ps  Peerpad: Start session",
    "n [global] <leader>pj  Peerpad: Join session",
    "n [global] <leader>pS  Peerpad: Switch session",
    "n [global] <leader>pq  Peerpad: Quit session",
    "n [global] <leader>sk  Search keymaps",
    "src/picker.rs",
    "crates/core/src/steel/picker.rs",
    "myPickerItem",
    "p_x_i_x_c_x_k_x_e_x_r",
    "peerpad_module",
    "PeerpadCore",
    "foo bar baz",
    "baz bar foo",
    "alpha beta gamma",
]
QUERIES = [
    ("peerpad_repro", "Peerpad", 200),
    ("peerpad_limit2", "Peerpad", 2),
    ("multi_word", "peerpad session", 200),
    ("multi_word_rev", "session peerpad", 200),
    ("picker_case", "picker", 200),
    ("picker_upper", "Picker", 200),
    ("foo_baz", "baz foo", 200),
    ("no_match", "zzzznotfound", 200),
]

PROBE = f"""
local raw = vim.json.decode({json.dumps(json.dumps(ITEMS))})
local queries = vim.json.decode({json.dumps(json.dumps(QUERIES))})
local dict_items = {{}}
for i, s in ipairs(raw) do dict_items[i] = {{ label = s, alt = s, id = i }} end
local out = {{}}
for _, q in ipairs(queries) do
  local labels = {{}}
  for i, it in ipairs(vim.fn.matchfuzzy(dict_items, q[2], {{ key = 'label', limit = q[3] }})) do
    labels[i] = it.label
  end
  out[q[1]] = labels
end
local alt = {{}}
for i, it in ipairs(vim.fn.matchfuzzy(dict_items, 'Peerpad', {{ key = 'alt', limit = 5 }})) do
  alt[i] = it.alt
end
out.custom_key = alt
vim.fn.writefile({{ vim.json.encode(out) }}, vim.env.PARITY_RESULT)
"""


def main() -> int:
    name = Path(__file__).stem
    rc = compare(name, PROBE)
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
