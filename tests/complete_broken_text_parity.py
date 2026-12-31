#!/usr/bin/env python3
"""CTRL-N and CTRL-P offer the words of nvim when text is no valid UTF-8 or has composing characters (#585).

A keyword search matches whole characters. The word index that answers for other buffers compared
bytes, so a lone lead byte before the cursor "matched" every character that starts with it and was
replaced by one of them. Each typed prefix below is completed from this buffer and from another one.

The index does not answer for a buffer with words of several classes, so composing characters are also
completed from buffers of Latin words alone. One typed byte needs another keyword character behind it,
and the new regexp engine takes the composing one for it: `e` is completed to `e` with an accent there.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local parts = { 'a', 'e\204\129', '\204\129', '\237\149\156', '\237', '\237\149', '\149', '\195', '\195\169', '\240\159\146\169',
  '\240\159', '\255', '\227\129\130', '-',
  -- Zero width joiner, skin tone, regional indicator, Hangul jamo: clusters without composing characters.
  '\226\128\141', '\240\159\143\189', '\240\159\135\176', '\225\132\146', '\225\133\161' }
local words, seen = {}, {}
local function add(w)
  if not seen[w] then
    seen[w] = true
    words[#words + 1] = w
  end
end
for _, a in ipairs(parts) do
  add(a)
  for _, b in ipairs(parts) do
    add(a .. b)
  end
end
local prefixes = vim.list_extend({}, words)
for _, prefix in ipairs(prefixes) do
  add(prefix .. 'a')
  add(prefix .. '\204\129')
end
local out = io.open('out', 'wb')
vim.cmd('set nomore hidden noswapfile complete=.,w,b,u belloff=all completeopt=menuone')
_G.items = 'none'
vim.keymap.set('i', '<F5>', function()
  local names = {}
  for i, item in ipairs(vim.fn.complete_info({ 'items' }).items) do
    names[i] = vim.inspect(item.word)
  end
  _G.items = table.concat(names, ' ')
  return ''
end, { expr = true })
local other = vim.api.nvim_get_current_buf()
local function complete(place, prefix, option, key, lines)
  vim.cmd('set ' .. option)
  vim.api.nvim_buf_set_lines(0, 0, -1, true, lines)
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  _G.items = 'none'
  vim.api.nvim_feedkeys(vim.keycode('A' .. key .. '<F5><Esc>'), 'tx', false)
  out:write(place, ' ', option, ' ', key, ' ', vim.inspect(prefix), ' -> ', vim.inspect(vim.fn.getline(1)), ' of ', _G.items, '\n')
end
vim.api.nvim_buf_set_lines(other, 0, -1, true, words)
vim.cmd('enew')
local here = vim.api.nvim_get_current_buf()
for _, place in ipairs({ 'other', 'here' }) do
  vim.api.nvim_buf_set_lines(other, 0, -1, true, place == 'other' and words or {})
  for _, prefix in ipairs(prefixes) do
    for _, how in ipairs({ { 'noignorecase', '<C-n>' }, { 'noignorecase', '<C-p>' }, { 'ignorecase', '<C-n>' } }) do
      local option, key = unpack(how)
      local lines = { prefix }
      if place == 'here' then
        vim.list_extend(lines, words)
      end
      complete(place, prefix, option, key, lines)
    end
  end
end
local mark, below = '\204\129', '\204\163'
local latin = {
  { 'e' .. mark .. ' e' .. mark .. 'clair cafe' .. mark }, { 'e' .. mark .. mark, 'ex' .. mark }, { 'e' .. below .. mark .. 'x', 'e' },
  { 'cafe', 'cafe' .. mark, 'cafe' .. mark .. 's' }, { 'e' .. mark, 'e' .. mark .. 'a', 'ea' }, { 'xe' .. mark, 'E' .. mark .. 'a' },
}
for number, text in ipairs(latin) do
  vim.api.nvim_buf_set_lines(other, 0, -1, true, text)
  for _, prefix in ipairs({ 'e', 'c', 'ca', 'caf', 'cafe', 'ex', 'E', 'e' .. mark, 'cafe' .. mark, 'e' .. below }) do
    for engine = 0, 2 do
      for _, case in ipairs({ 'noignorecase', 'ignorecase' }) do
        for _, key in ipairs({ '<C-n>', '<C-p>' }) do
          complete('latin ' .. number, prefix, case .. ' regexpengine=' .. engine, key, { prefix })
        end
      end
    end
  end
end
out:close()
vim.cmd('qa!')
"""


def run(binary: str) -> list[bytes]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "s.lua").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.lua"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_bytes().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    assert len(got) == len(want) > 2000, f"{len(got)} rows, nvim has {len(want)}"
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:8]:
        print(f"FAIL\n  rvim {ours!r}\n  nvim {theirs!r}")
    print(f"completion of broken UTF-8: {len(want)} rows, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
