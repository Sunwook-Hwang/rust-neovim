#!/usr/bin/env python3
"""Word motions, word operators and word text objects go where nvim 0.12.6 goes.

A motion passes the characters of one class of a line in one go. Where that run must stop is what this
compares: at the last character of a line (`cw`, `dw` and `yw` of the last word), at white space over
several lines and empty lines, at a composing character behind an ASCII one, at multibyte text, with
another 'iskeyword', for WORDs, with counts, in Visual mode and with 'selection' "exclusive".

Usage: word_run_motion_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

ROOT = Path(__file__).resolve().parents[1]
PROBE = r"""
local texts = {
  { 'foo bar  baz', '', '  one\ttwo.three', '\t\t\tf', 'x', '   ', 'a.b..c  ', 'last word' },
  { 'e\204\129a be\204\129 \204\129c', 'a\204\129', ' \204\129 x', 'ab\236\131\129cd \237\149\156\234\184\128 ab', '\195\169t\195\169 a\195\169', '', '\227\128\130a,b' },
  { '', '', 'a', '', '\t', 'b-c_d#e  f', ('w'):rep(300) .. ' ' .. ('.'):rep(70) .. ('  '):rep(40) .. 'end', ' ' },
}
local motions = { 'w', 'W', 'e', 'E', 'b', 'B', 'ge', 'gE', '3w', '2e', '2b', '5W', '2ge' }
local changes = { 'dw', 'dW', 'de', 'cwQ', 'cWQ', '2cwQ', 'ceQ', 'db', 'dge', 'yw', 'yiw', 'yaw', 'yiW', 'yaW', 'y2aw', 'y3iw',
  'diw', 'daw', 'ciwQ', 'viwy', 'vawy', 'viwiwy', 'vlawd', 'vhiwy', 'vhawy', 'vey', 'vwd', 'gUaw', 'dvb' }
local out = {}
local function run(tag, lines, keys)
  for row, line in ipairs(lines) do
    local from = 0
    while true do
      vim.api.nvim_buf_set_lines(0, 0, -1, true, lines)
      vim.api.nvim_win_set_cursor(0, { row, from })
      vim.fn.setreg('"', '')
      local at = vim.api.nvim_win_get_cursor(0)[2]
      pcall(vim.cmd, 'silent! normal! ' .. keys)
      local pos = vim.fn.getpos('.')
      out[#out + 1] = table.concat({ tag, keys, row, from, pos[2], pos[3], pos[4], vim.fn.mode(),
        vim.fn.string(vim.fn.getreg('"')), keys:find('^[dcg]') and vim.fn.string(vim.fn.getline(1, '$')) or '' }, ' ')
      vim.cmd('normal! \27')
      -- of a long line only its first columns and where its runs meet
      from = from + (from > 12 and from < #line - 160 and 60 or from > 12 and #line > 100 and 13 or 1)
      if from >= #line then break end
    end
  end
end
for number, lines in ipairs(texts) do
  for name, set in pairs_sorted({ plain = '', word = 'setlocal iskeyword+=-,.,#', none = 'setlocal iskeyword=',
    exclusive = 'set selection=exclusive', all = 'set virtualedit=all', arabic = 'set arabicshape termbidi' }) do
    vim.cmd('set all& | enew! | ' .. (set == '' and 'let g:none = 1' or set))
    for _, keys in ipairs(motions) do run(number .. name, lines, keys) end
    for _, keys in ipairs(changes) do run(number .. name, lines, keys) end
  end
end
vim.fn.writefile(out, 'answers')
vim.cmd('qa!')
"""
SORTED = r"""
local function pairs_sorted(of)
  local names = vim.tbl_keys(of)
  table.sort(names)
  local at = 0
  return function()
    at = at + 1
    return names[at], of[names[at]]
  end
end
"""


def answers(binary: str) -> list[str]:
    with same_directory() as home:
        (home / "probe.lua").write_text(SORTED + PROBE)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-S", "probe.lua"],
            cwd=home,
            env=editor_env(binary, home),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=120,
            check=False,
        )
        found = home / "answers"
        assert found.exists(), f"{binary}: no answers, exit {done.returncode}: {done.stderr[-600:]}"
        return found.read_text(errors="backslashreplace").splitlines()


def main() -> int:
    binary = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi"
    ours, theirs = answers(str(binary.resolve())), answers(str(oracle_path()))
    if len(theirs) < 38000:
        print(f"FAIL word_run_motion_parity: nvim gave {len(theirs)} answers")
        return 1
    wrong = [(a, b) for a, b in zip(ours, theirs) if a != b]
    if wrong or len(ours) != len(theirs):
        for ours_at, theirs_at in wrong[:3]:
            print(f"rvim {ours_at[:300]}\nnvim {theirs_at[:300]}")
        print(f"FAIL word_run_motion_parity: {len(wrong)} of {len(theirs)} answers differ, {len(ours)} given")
        return 1
    print(f"PASS word_run_motion_parity ({len(theirs)} answers)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
