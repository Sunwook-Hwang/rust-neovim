#!/usr/bin/env python3
"""Counts and offsets in text that is no valid UTF-8 are the ones of nvim (#584).

nvim measures a sequence that the text (or the asked length) cuts off by its lead byte, as one
character; vim.str_utfindex() of rvim decoded past the asked length and counted its bytes one by
one. This feeds the Lua and Vimscript index functions and the on_bytes counts every short mix of
lead, continuation, illegal and plain bytes.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
-- Bytes: plain, NUL, continuation, leads of 2 to 6 bytes, illegal.
local parts = { 'y', '\0', '\130', '\204\129', '\195', '\226', '\226\130', '\226\130\172', '\240', '\240\159',
  '\240\159\146', '\240\159\146\169', '\248\136\128', '\252\132\128\128\128\128', '\255', '\237' }
local texts = { '' }
for _, a in ipairs(parts) do
  texts[#texts + 1] = a
  for _, b in ipairs(parts) do
    texts[#texts + 1] = a .. b
    for _, c in ipairs(parts) do
      texts[#texts + 1] = a .. b .. c
    end
  end
end
local out = io.open('out', 'wb')
local function show(...)
  local t = {}
  for i = 1, select('#', ...) do
    t[i] = tostring((select(i, ...))):gsub('^.-:%d+: ', '')
  end
  return table.concat(t, ',')
end
local function call(f, ...)
  return show(select(2, pcall(f, ...)))
end
local deleted
vim.api.nvim_buf_attach(0, false, { on_bytes = function() end, utf_sizes = true,
  on_lines = function(_, _, _, _, _, _, bytes, points, units) deleted = show(bytes, points, units) end })
for _, s in ipairs(texts) do
  local row = { vim.inspect(s) }
  for i = 0, #s + 1 do
    for _, enc in ipairs({ 'utf-8', 'utf-16', 'utf-32' }) do
      for _, strict in ipairs({ true, false }) do
        row[#row + 1] = call(vim.str_utfindex, s, enc, i, strict)
        row[#row + 1] = call(vim.str_byteindex, s, enc, i, strict)
      end
    end
    row[#row + 1] = call(vim._str_utfindex, s, i)
    row[#row + 1] = call(vim._str_byteindex, s, i, true)
    row[#row + 1] = call(vim._str_byteindex, s, i, false)
    row[#row + 1] = call(vim.str_utf_start, s, i)
    row[#row + 1] = call(vim.str_utf_end, s, i)
    if not s:find('\0') then
      for _, f in ipairs({ 'byteidx', 'byteidxcomp', 'charidx', 'utf16idx', 'strcharpart', 'strgetchar', 'strpart' }) do
        row[#row + 1] = vim.inspect(call(vim.fn[f], s, i))
      end
    end
  end
  row[#row + 1] = table.concat(vim.str_utf_pos(s), ',')
  if not s:find('\0') then
    for _, f in ipairs({ 'strchars', 'strcharlen', 'strutf16len', 'strwidth', 'strtrans', 'reverse' }) do
      row[#row + 1] = vim.inspect(call(vim.fn[f], s))
    end
    row[#row + 1] = vim.inspect(vim.fn.split(s, '\\zs'))
    row[#row + 1] = vim.inspect(vim.fn.str2list(s))
  end
  vim.api.nvim_buf_set_lines(0, 0, -1, true, { s, 'z' })
  vim.api.nvim_buf_set_lines(0, 0, 1, true, {})
  row[#row + 1] = deleted
  out:write(table.concat(row, ' '), '\n')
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
    assert len(got) == len(want) > 4000, f"{len(got)} rows, nvim has {len(want)}"
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:6]:
        print(f"FAIL\n  rvim {ours!r}\n  nvim {theirs!r}")
    print(f"indices in broken UTF-8: {len(want)} texts, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
