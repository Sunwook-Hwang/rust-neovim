#!/usr/bin/env python3
"""The undo tree is the one of nvim, whatever was undone, redone, dropped and written.

The steps of a buffer have owners and find each other by ID. A pseudo-random walk makes changes,
goes back and forward by step, by number and by write, forgets steps, joins them and lowers
'undolevels', in small buffers and with steps of many entries. After each action the text, the
cursor, the marks and undotree() must be those of nvim 0.12.6, and so after the way through an undo
file and through a preview of 'inccommand'.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local out = {}
vim.cmd('set nofsync noswapfile hidden')
local seed = 1
local function random(n)
  seed = (seed * 1103515245 + 12345) % 2147483648
  return math.floor(seed / 65536) % n + 1
end
local function close() vim.cmd('let &g:undolevels = &g:undolevels') end
local function keys(text)
  vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes(text, true, false, true), 'nx', false)
end
local function strip(entries)
  local r = {}
  for i, e in ipairs(entries) do
    r[i] = { e.seq, e.save or 0, e.newhead or 0, e.curhead or 0, e.alt and strip(e.alt) or 0 }
  end
  return r
end
local function state(what)
  local t = vim.fn.undotree()
  local marks = {}
  for _, m in ipairs({ "'a", "'b", "'[", "']", "'<", "'>", "'." }) do marks[#marks + 1] = vim.fn.getpos(m) end
  local ns = vim.api.nvim_create_namespace('undo-tree')
  out[#out + 1] = vim.json.encode({ what, vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getcurpos(), marks,
    t.seq_cur, t.seq_last, t.save_cur, t.save_last, t.synced, strip(t.entries), vim.bo.modified,
    vim.api.nvim_buf_get_extmarks(0, ns, 0, -1, {}) })
end
-- nvim crashes when it forgets the first step of a buffer and that has another branch.
local function may_forget()
  local first = vim.fn.undotree().entries[1]
  return first and not first.alt
end
local function undolist()
  return (vim.fn.execute('undolist'):gsub('%d+ seconds? ago', 'ago'):gsub('%d%d:%d%d:%d%d', 'ago'):gsub(' +', ' '))
end
local n = 0
local actions = {
  function() n = n + 1; keys('A' .. n .. '<Esc>'); return 'append' end,
  function() n = n + 1; keys('o' .. n .. '<Esc>'); return 'open' end,
  function() keys('dd'); return 'dd' end,
  function() keys('x'); return 'x' end,
  function() local l = random(vim.fn.line('$')); vim.fn.cursor(l, 1); return 'line' end,
  function() keys('ma'); return 'mark a' end,
  function() keys('mb'); return 'mark b' end,
  function() keys('Vj<Esc>'); return 'visual' end,
  function() close(); vim.cmd('silent! g/./s/$/+/'); return 'global' end,
  function() close(); vim.cmd('silent! g/[02468]/normal! ddp'); return 'global ddp' end,
  -- More lines than the ten entries that are looked at, in and out of order.
  function() close(); for i = 1, 14 do vim.cmd('silent! ' .. (i * 5 % 13 + 1) .. 's/$/' .. i .. '/') end; return 'scattered' end,
  function() close(); vim.cmd('silent! 1,3d | 1put | 2s/^/>/ | 1s/^/</ | 2s/^/=/'); return 'mixed' end,
  function() keys('u'); return 'u' end,
  function() keys('u'); return 'u' end,
  function() keys('3u'); return '3u' end,
  function() keys('<C-r>'); return 'redo' end,
  function() keys('2<C-r>'); return '2 redo' end,
  function() keys('g-'); return 'g-' end,
  function() keys('g+'); return 'g+' end,
  function() keys('4g-'); return '4g-' end,
  function() keys('U'); return 'U' end,
  function() local s = random(vim.fn.undotree().seq_last + 2) - 1; pcall(vim.cmd, 'silent! undo ' .. s); return 'undo ' .. s end,
  function() local c = random(4); vim.cmd('silent! earlier ' .. c); return 'earlier ' .. c end,
  function() local c = random(4); vim.cmd('silent! later ' .. c); return 'later ' .. c end,
  function() vim.cmd('silent write! text'); return 'write' end,
  function() vim.cmd('silent! earlier 1f'); return 'earlier 1f' end,
  function() vim.cmd('silent! later 1f'); return 'later 1f' end,
  function() vim.cmd('silent! later 1d'); return 'later 1d' end,
  function() if may_forget() then vim.cmd('silent! undo!') end; return 'forget' end,
  function()
    local s = vim.fn.undotree().seq_cur - random(3)
    if may_forget() then pcall(vim.cmd, 'silent! undo! ' .. s) end
    return 'forget to ' .. s
  end,
  function() vim.cmd('silent! undojoin | s/$/j/'); return 'join' end,
  function() vim.cmd('silent! wundo! tree'); vim.cmd('silent! rundo tree'); return 'undo file' end,
}
for round = 1, 60 do
  vim.cmd('enew!')
  local levels = ({ 1000, 1000, 5, 3, 1, 0 })[round % 6 + 1]
  vim.bo.undolevels = levels
  local lines = {}
  for i = 1, ({ 1, 3, 20 })[round % 3 + 1] do lines[i] = 'l' .. i end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  if round % 2 == 0 then
    local ns = vim.api.nvim_create_namespace('undo-tree')
    vim.api.nvim_buf_set_extmark(0, ns, #lines - 1, 1, {})
  end
  for step = 1, 70 do
    local ok, what = pcall(actions[random(#actions)])
    state({ round, levels, step, ok and what or 'error' })
  end
  -- All of the tree is reached, and none of it is damaged.
  for seq = 0, vim.fn.undotree().seq_last do
    local ok = pcall(vim.cmd, 'silent undo ' .. seq)
    state({ round, 'reach', seq, ok })
  end
  out[#out + 1] = vim.json.encode({ round, undolist() })
  vim.cmd('bwipe!')
end

-- A preview takes the steps away and gives them back; so it is when it is left and when it is done.
vim.o.inccommand = 'nosplit'
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two', 'one' })
close()
for _, text in ipairs({ ':%s/one/1/<Esc>', ':%s/one/2/<CR>', 'u', ':%s/two/3/<Esc>', '<C-r>', 'u', ':%s/one/4/<CR>', 'u' }) do
  keys(text)
  state({ 'preview', text })
end

-- What an autocommand and a listener see and do while a step is undone.
local ns = vim.api.nvim_create_namespace('undo-tree')
vim.api.nvim_buf_attach(0, false, { on_lines = function(_, _, tick, first, last, new)
  local t = vim.fn.undotree()
  out[#out + 1] = vim.json.encode({ 'lines', first, last, new, t.seq_cur, t.seq_last, strip(t.entries),
    pcall(vim.api.nvim_buf_set_lines, 0, 0, 1, false, { 'no' }) })
end })
for _, text in ipairs({ 'Ax<Esc>', 'dd', 'u', 'u', '<C-r>', 'g-', 'g+', 'yyp', 'U', 'u' }) do
  keys(text)
  state({ 'listener', text })
end
vim.fn.writefile(out, 'answers')
vim.cmd('qall!')
"""


def answers(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory).resolve()
        script = home / "script.lua"
        script.write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-i", "NONE", "-n", "-S", str(script), "-c", "cquit"],
            cwd=home,
            env=editor_env(binary, home),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=300,
            check=False,
        )
        found = home / "answers"
        assert found.exists(), f"{binary}: no answers, exit {done.returncode}: {done.stderr[-600:]}"
        return found.read_text().splitlines()


def main() -> int:
    ours, theirs = answers(str(Path(sys.argv[1]).resolve())), answers(str(oracle_path()))
    if len(theirs) < 4000:
        print(f"FAIL undo_tree_parity: nvim gave {len(theirs)} answers")
        return 1
    wrong = [(a, b) for a, b in zip(ours, theirs) if a != b]
    if wrong or len(ours) != len(theirs):
        for ours_at, theirs_at in wrong[:3]:
            print(f"rvim {ours_at}\nnvim {theirs_at}")
        print(f"FAIL undo_tree_parity: {len(wrong)} of {len(theirs)} answers differ, {len(ours)} given")
        return 1
    print(f"PASS undo_tree_parity ({len(theirs)} answers)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
