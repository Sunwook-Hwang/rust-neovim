#!/usr/bin/env python3
"""Text put into a buffer from a register or a paste: same result as nvim, at a cost linear in its size.

`<C-r>"` types the register through the stuff buffer. Every read used to move the text still waiting
there, so 40,000 lines took 30 s (#187).

1. Every way to insert a register or a paste, for each register type and for the options that change
   typed text, in a small buffer and in a file of 20 MB: text, cursor and undo equal nvim's.
2. Four times the text retires at most five times the instructions (macOS; no wall-clock time).
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

LARGE_LINES = 300_000
MATRIX = r"""
local out, results = ...
local api, fn = vim.api, vim.fn
local function keys(text) return api.nvim_replace_termcodes(text, true, false, true) end
local function feed(text) api.nvim_feedkeys(keys(text), 'tx', false) end
local function list() return fn.getreg('"', 1, true) end
local function streamed(size)
  local text, at = fn.getreg('"'):gsub('%z', ''), 1
  while at <= #text do
    api.nvim_paste(text:sub(at, at + size - 1), true, at == 1 and 1 or 2)
    at = at + size
  end
  api.nvim_paste('', true, 3)
end
_G.streamed = streamed
local rows = {}
local function row(name, run) rows[#rows + 1] = { name, run } end
for _, how in ipairs({ '<C-r>', '<C-r><C-r>', '<C-r><C-o>', '<C-r><C-p>' }) do
  row(how, function() feed('i' .. how .. '"<Esc>') end)
  row('A ' .. how, function() feed('A' .. how .. '"tail<Esc>') end)
end
row('<C-r>=', function() feed('i<C-r>=getreg()<CR><Esc>') end)
row('count', function() feed('3i<C-r>"x<Esc>') end)
row('repeat', function() feed('i<C-r>"<Esc>j.') end)
row('two in a mapping', function()
  vim.keymap.set('i', 'Q', '<C-r>"-<C-r>"', { noremap = true })
  feed('iQ<Esc>')
  vim.keymap.del('i', 'Q')
end)
row('macro', function() fn.setreg('q', keys('i<C-r>"<Esc>j')) feed('2@q') end)
row('replace mode', function() feed('R<C-r>"<Esc>') end)
row('paste', function() api.nvim_paste(table.concat(list(), '\n'), true, -1) end)
row('streamed paste', function() streamed(7) end)
row('streamed paste in insert mode', function() feed('i<Cmd>lua streamed(7)<CR><Esc>') end)
for _, kind in ipairs({ 'c', 'l', 'b' }) do
  row('nvim_put ' .. kind, function() api.nvim_put(list(), kind, true, true) end)
end
row(':put', function() vim.cmd('put') end)
row(':put!', function() vim.cmd('put!') end)
row(':put =', function() vim.cmd("put =getreg('\"', 1, 1)") end)
for _, how in ipairs({ 'p', 'P', '3p', '3P', 'gp', ']p' }) do row(how, function() feed(how) end) end
row('"=p', function() feed('"=getreg()<CR>p') end)

local text = { 'plain words to wrap at a small width', '    indented {', '\ttab \22 end', '', '한글 é \128\254 raw', 'if (x) {', 'y;', '}' }
local long = {}
for i = 1, 300 do long[i] = text[i % #text + 1] end
local settings = { '', 'noautoindent', 'textwidth=20', 'textwidth=20 formatoptions+=aw', 'smartindent', 'cindent', 'paste', 'expandtab shiftwidth=3 softtabstop=3' }
if vim.g.large then settings = { '', 'textwidth=20' } end
for _, setting in ipairs(settings) do
  vim.cmd('set autoindent& textwidth& formatoptions& smartindent& cindent& expandtab& shiftwidth& softtabstop&')
  if setting ~= '' then vim.cmd('set ' .. setting) end
  for _, kind in ipairs({ 'l', 'c', 'b' }) do
    for size, content in pairs({ short = text, long = long }) do
      if size == 'short' or setting == '' then
        for _, r in ipairs(rows) do
          fn.setreg('"', content, kind)
          local middle, count = math.floor(fn.line('$') / 2) + 1, fn.line('$')
          api.nvim_win_set_cursor(0, { middle, 3 })
          vim.v.errmsg = ''
          local ok, err = pcall(r[2])
          local added = fn.line('$') - count
          local seen = api.nvim_buf_get_lines(0, middle - 3, middle + math.max(added, 0) + 3, false)
          local cursor = api.nvim_win_get_cursor(0)
          vim.cmd('silent! undo')
          local undone = api.nvim_buf_get_lines(0, middle - 3, middle + 3, false)
          results[('%s | %s | %s | %s'):format(r[1], kind, size, setting)] = {
            ok, ok and '' or tostring(err):gsub('^.-:%d+: ', ''), vim.v.errmsg, added,
            fn.sha256(table.concat(seen, '\n')), cursor, fn.line('$'), fn.sha256(table.concat(undone, '\n')),
          }
          while fn.line('$') ~= count and fn.undotree().seq_cur > 0 do vim.cmd('silent undo') end
        end
      end
    end
  end
  vim.cmd('set nopaste')
end
results.whole = fn.sha256(table.concat(api.nvim_buf_get_lines(0, 0, -1, true), '\n'))
local file = assert(io.open(out, 'w'))
file:write(vim.json.encode(results))
file:close()
"""
SCALING = r"""
local lines = {}
for i = 1, vim.g.count do lines[i] = ('line %d some text here'):format(i) end
vim.fn.setreg('"', lines, 'l')
vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes('i<C-r>"<Esc>', true, false, true), 'tx', false)
assert(vim.fn.line('$') == vim.g.count + 1)
vim.cmd('qa!')
"""


def matrix(binary: str, scratch: Path, large: Path | None) -> dict[str, object]:
    out, script = scratch / "out.json", scratch / "matrix.lua"
    script.write_text(f"local function run(...) {MATRIX} end\nrun({json.dumps(str(out))}, {{}})\nvim.cmd('qa!')\n",
                      encoding="utf-8")
    out.unlink(missing_ok=True)
    run = subprocess.run(
        [binary, "--clean", "--headless", "-n", "--cmd", f"let g:large = {'v:true' if large else 'v:false'}",
         *([str(large)] if large else []), "-c", f"luafile {script}", "-c", "cquit"],
        env=editor_env(binary), capture_output=True, text=True, timeout=600, stdin=subprocess.DEVNULL, check=False)
    if run.returncode or not out.exists():
        raise SystemExit(f"FAIL: {binary} exits {run.returncode}: {run.stderr[-600:]}")
    return json.loads(out.read_text(encoding="utf-8"))


def instructions(binary: str, scratch: Path, count: int) -> int:
    script = scratch / "scaling.lua"
    script.write_text(SCALING, encoding="utf-8")
    run = subprocess.run(
        ["/usr/bin/time", "-l", binary, "--clean", "--headless", "-n", "--cmd", f"let g:count = {count}",
         "-c", f"luafile {script}", "-c", "cquit"],
        env=editor_env(binary), capture_output=True, text=True, timeout=600, stdin=subprocess.DEVNULL, check=False)
    retired = re.search(r"(\d+)\s+instructions retired", run.stderr)
    if run.returncode or not retired:
        raise SystemExit(f"FAIL: {count} lines: exit {run.returncode}: {run.stderr[-600:]}")
    return int(retired[1])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle, failures = parser.parse_args().binary, oracle_path(), 0
    with tempfile.TemporaryDirectory(prefix="register-paste-") as directory:
        scratch = Path(directory)
        if oracle:
            large = scratch / "large.txt"
            large.write_text("".join(f"line {i} of the large file with some more text to fill it {i * 7}\n"
                                     for i in range(LARGE_LINES)), encoding="utf-8")
            for name, path in (("small buffer", None), ("large file", large)):
                expected, actual = matrix(oracle, scratch, path), matrix(binary, scratch, path)
                different = [key for key in expected if actual.get(key) != expected[key]]
                for key in different[:12]:
                    print(f"FAIL {name}: {key}\n  nvim: {expected[key]}\n  rvim: {actual.get(key)}")
                failures += len(different)
                print(f"{name}: {len(expected) - len(different)}/{len(expected)} rows equal nvim")
        else:
            print("SKIP: no nvim 0.12.6 to compare with")
        if sys.platform == "darwin":
            few, many = instructions(binary, scratch, 10_000), instructions(binary, scratch, 40_000)
            print(f'<C-r>": 40,000 lines retire {many / few:.1f}x the instructions of 10,000')
            failures += many > 5 * few
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
