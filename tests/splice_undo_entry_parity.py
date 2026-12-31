#!/usr/bin/env python3
"""Text that goes away without undo still gives a buffer its first undo entry, as in nvim (#603).

The quickfix window is filled again without undo information. nvim makes an undo entry for the marks
in the text that went away, even when there is none, so `undotree().seq_last` counts each time a list
of two or more entries was shown, `:earlier` has a change to go to and the change list has an entry.
rvim made the entry only for a buffer with marks.

Quickfix and location list windows, `:edit` of a changed file with every kind of 'undoreload',
terminal buffers and API edits, each with and without a mark in the buffer: the undo tree, the change
list and what `:earlier`, `:later`, `:undolist` and `u` say must be the same after every step.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local api, fn = vim.api, vim.fn
local out = {}
local ns = api.nvim_create_namespace('t')
local function state(buf)
  local tree = fn.undotree(buf)
  local kept = {}
  for _, e in ipairs(tree.entries) do kept[#kept + 1] = e.seq .. (e.save and 's' .. e.save or '') end
  return ('last %d cur %d entries %s changes %d lines %d tick %d'):format(tree.seq_last, tree.seq_cur,
    table.concat(kept, ','), #fn.getchangelist(buf)[1], #fn.getbufline(buf, 1, '$'), api.nvim_buf_get_changedtick(buf))
end
local function say(cmd)
  local ok, text = pcall(fn.execute, cmd)
  text = tostring(text):gsub(vim.pesc(fn.getcwd()), ''):gsub('%d+ seconds? ago', 'AGO'):gsub('%d%d:%d%d:%d%d', 'AGO')
  return cmd .. ' ' .. tostring(ok) .. ' ' .. text:gsub('\n', '/'):gsub('%S*t%.lua', 'T'):sub(-90)
end
local function step(label, buf, cmd)
  local ok, err = pcall(vim.cmd, cmd)
  out[#out + 1] = table.concat({ label, cmd, ok and '' or (tostring(err):gsub('%S*t%.lua', 'T'):sub(-60)), state(buf) }, ' | ')
end
local function mark(buf, on)
  if on then api.nvim_buf_set_extmark(buf, ns, 0, 0, {}) end
end
vim.o.more = false

for _, on in ipairs({ false, true }) do
  for _, l in ipairs({ 'c', 'l' }) do
    vim.cmd('silent! only! | edit f1')
    local label = l .. (on and ' marks' or ' plain')
    vim.cmd(l .. [[getexpr ["f1:1:z","f2:1:z","f1:1:y"] ]])
    vim.cmd(l == 'c' and 'copen' or 'lopen')
    local buf = api.nvim_get_current_buf()
    mark(buf, on)
    local set = l == 'c' and 'call setqflist(' or 'call setloclist(0, '
    for _, cmd in ipairs({
      set .. "[], 'r')", set .. "[{'text': 'a'}, {'text': 'b'}], 'r')", set .. "[{'text': 'c'}], 'a')",
      l .. 'getexpr []', l .. 'vimgrep /a/j f1 f2', l .. 'vimgrep /a/j f1 f2', l .. 'older', l .. 'older', l .. 'newer',
      'silent! ' .. l .. 'vimgrep /zzz/j f1', l .. 'getexpr ["f1:1:z"]', l .. 'addexpr ["f1:1:z","f2:1:y"]',
      set .. "[], 'f')",
    }) do
      cmd = cmd:gsub('^cvimgrep', 'vimgrep'):gsub(' cvimgrep', ' vimgrep')
      step(label, buf, cmd)
      mark(buf, on)
      for _, c in ipairs({ 'earlier 3', 'later 2', 'undolist', 'normal! u' }) do out[#out + 1] = say(c) end
      out[#out + 1] = state(buf)
    end
    vim.cmd('silent! bwipe!')
  end
  for _, reload in ipairs({ 0, 2, 10000, -1 }) do
    vim.o.undoreload = reload
    fn.writefile({ 'one', 'two', 'three' }, 'r')
    vim.cmd('edit! r')
    local buf = api.nvim_get_current_buf()
    local label = 'reload ' .. reload .. (on and ' marks' or ' plain')
    mark(buf, on)
    for _, cmd in ipairs({ 'edit!', 'call setline(1, "x")', 'edit!', 'undo', "call writefile(['new'], 'r') | checktime | edit", 'undo', '%d', 'undo', 'edit!' }) do
      step(label, buf, cmd)
      mark(buf, on)
    end
    vim.cmd('bwipe!')
  end
  for _, lines in ipairs({ { 'a' }, { 'a', 'b', 'c' } }) do
    vim.cmd('enew!')
    local buf = api.nvim_get_current_buf()
    api.nvim_buf_set_lines(buf, 0, -1, false, lines)
    mark(buf, on)
    local label = 'terminal ' .. #lines .. (on and ' marks' or ' plain')
    local chan = api.nvim_open_term(buf, {})
    out[#out + 1] = label .. state(buf)
    for _, text in ipairs({ 'one\r\ntwo', ('l\r\n'):rep(60), '\27[2J\27[3J\27[H' }) do
      api.nvim_chan_send(chan, text)
      vim.cmd('redraw')
      out[#out + 1] = label .. state(buf)
    end
    vim.cmd('bwipe!')
  end
  for _, levels in ipairs({ 1000, 0, -1 }) do
    vim.cmd('enew!')
    vim.bo.undolevels = levels
    local buf = api.nvim_get_current_buf()
    mark(buf, on)
    for _, cmd in ipairs({ "call setline(1, ['a','b','c'])", '2d', 'undo', '%s/a/bb/', 'lua vim.api.nvim_buf_set_text(0, 0, 0, 0, 1, {})', '1,2join', '$m0', 'undo 0', 'redo' }) do
      step('undolevels ' .. levels .. (on and ' marks' or ' plain'), buf, cmd)
    end
    vim.cmd('bwipe!')
  end
end
local f = assert(io.open(vim.env.OUT, 'wb'))
f:write(table.concat(out, '\n'))
f:close()
vim.cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT)
        (home / "f1").write_text("a\nab\n")
        (home / "f2").write_text("a\n")
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"],
            cwd=home, env=editor_env(binary, home, OUT=str(home / "out")), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-1500:]}"
        return out.read_text(errors="backslashreplace").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    got, want = run(rvim), run(str(oracle_path()))
    assert len(got) == len(want) > 450, (len(got), len(want))
    wrong = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in wrong[:12]:
        print(f"FAIL rvim {ours}\n     nvim {theirs}")
    print(f"undo entry of text that goes away: {len(want)} states, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
