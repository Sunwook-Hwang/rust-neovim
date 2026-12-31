#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""Lossless raw bytes (Gap 16): K_SPECIAL 0x80 in nvim_get_keymap `lhsraw`, keytrans of it
(vim.fn and nvim_call_function), leader-prefix strip + keytrans, setreg/getreg binary
round trip, strlen, mixed UTF-8 + invalid bytes, g: variable round trip,
rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
vim.keymap.set('x', '<Plug>(MatchitVisualTextObject)', '<Plug>(MatchitVisualMultiBackward)o<Plug>(MatchitVisualMultiForward)', { remap = true })
vim.keymap.set('n', ' <Plug>(LeaderPlugTest)', '<Cmd>echo 1<CR>', { silent = true })

local xmaps = vim.api.nvim_get_keymap('x')
local plug_lhsraw = nil
for _, m in ipairs(xmaps) do
  if m.lhs == '<Plug>(MatchitVisualTextObject)' then
    plug_lhsraw = m.lhsraw
    break
  end
end

local nmaps = vim.api.nvim_get_keymap('n')
local leader_lhsraw = nil
for _, m in ipairs(nmaps) do
  if m.lhs == ' <Plug>(LeaderPlugTest)' then
    leader_lhsraw = m.lhsraw
    break
  end
end

-- Keytrans via both vim.fn.keytrans and nvim_call_function
local plug_keytrans = vim.fn.keytrans(plug_lhsraw)
local plug_keytrans_api = vim.api.nvim_call_function('keytrans', { plug_lhsraw })
local plug_strlen = vim.fn.strlen(plug_lhsraw)

-- Substring stripping the leading space (leader-prefixed lhsraw)
local leader_rest_keytrans = vim.fn.keytrans(string.sub(leader_lhsraw, 2))

-- Binary / K_SPECIAL register round-trip via setreg / getreg
local raw_term = vim.api.nvim_replace_termcodes('<Plug>foo<C-a><F1>', true, true, true)
vim.fn.setreg('a', raw_term)
local got_a = vim.fn.getreg('a')

-- Mixed UTF-8 + non-UTF-8 bytes (0x80, 0xFD, 0xFE, 0xFF) via eval hex string + setreg/getreg
local mixed = vim.api.nvim_eval('"한글\x80\xfdS\xfe\xff🚀"')
vim.fn.setreg('b', mixed)
local got_b = vim.fn.getreg('b')

local res = {
  plug_keytrans = plug_keytrans,
  plug_keytrans_api = plug_keytrans_api,
  plug_strlen = plug_strlen,
  leader_rest_keytrans = leader_rest_keytrans,
  reg_a_keytrans = vim.fn.keytrans(got_a),
  reg_a_strlen = vim.fn.strlen(got_a),
  reg_a_eq = (got_a == raw_term),
  reg_b_strlen = vim.fn.strlen(got_b),
  reg_b_keytrans = vim.fn.keytrans(got_b),
  reg_b_eq = (got_b == mixed),
  -- Round-trip through g: variable
  g_var_ok = (function()
    vim.g.raw_bytes_test = plug_lhsraw
    return vim.fn.keytrans(vim.g.raw_bytes_test)
  end)(),
}

vim.fn.writefile({ vim.json.encode(res) }, vim.env.PARITY_RESULT)
"""

EXPECTED = {
    "plug_keytrans": "<Plug>(MatchitVisualTextObject)",
    "leader_rest_keytrans": "<Plug>(LeaderPlugTest)",
    "reg_a_eq": True,
    "reg_b_eq": True,
}


def check(got: dict) -> list[str]:
    return [f"{k}: expected {v!r}, got {got.get(k)!r}" for k, v in EXPECTED.items() if got.get(k) != v]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
