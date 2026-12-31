#!/usr/bin/env python3
"""What is already gone, or was never there, gives the answer of nvim.

- nvim_del_autocmd() of an id that was deleted before succeeds until the lists of autocommands are
  cleaned up, and creating a group with `clear` does that even when the group has none.
- histdel() with a pattern that does not compile is no error when that history is empty.
- `:e FILE` in an empty 'nofile' buffer counts as its first change, in other empty buffers it does not.
"""

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local api, fn, out = vim.api, vim.fn, {}
local function row(...) out[#out + 1] = vim.inspect({ ... }, { newline = '', indent = '' }) end

local between = {
  none = function() end,
  ['a new group'] = function() api.nvim_create_augroup('g1', { clear = true }) end,
  ['a group that is there'] = function() api.nvim_create_augroup('g1', { clear = true }) end,
  ['a group that is not cleared'] = function() api.nvim_create_augroup('g2', { clear = false }) end,
  ['another autocommand'] = function() api.nvim_create_autocmd('User', { pattern = 'x', command = 'let x = 1' }) end,
  ['nvim_clear_autocmds, none matches'] = function() api.nvim_clear_autocmds({ group = 'g0' }) end,
  ['nvim_clear_autocmds of an event'] = function() api.nvim_clear_autocmds({ event = 'BufAdd' }) end,
  ['augroup'] = function() vim.cmd('augroup g3 | augroup END') end,
  ['augroup!'] = function() vim.cmd('augroup g4 | augroup END | augroup! g4') end,
  ['autocmd! of a group'] = function() vim.cmd('autocmd! g0') end,
  ['autocmd! of an event'] = function() vim.cmd('autocmd! g0 BufAdd') end,
  ['autocmd! of a pattern'] = function() vim.cmd('autocmd! g0 BufAdd *.none') end,
  ['a listing'] = function() fn.execute('autocmd g0') end,
  ['an event that runs'] = function() vim.cmd('doautocmd User x') end,
  ['an event without autocommands'] = function() vim.cmd('silent! doautocmd User nothing') end,
}
api.nvim_create_augroup('g0', {})
for _, name in ipairs(vim.fn.sort(vim.tbl_keys(between))) do
  for _, event in ipairs({ 'User', 'BufAdd', 'CursorMoved' }) do
    local id = api.nvim_create_autocmd(event, { pattern = 'D', command = 'echo' })
    api.nvim_del_autocmd(id)
    between[name]()
    row(name, event, pcall(api.nvim_del_autocmd, id))
    row(name, event, pcall(api.nvim_del_autocmd, id))
  end
end

local names, patterns = { ':', '/', '=', '@', '>', 'cmd', 'none', '' }, { '~', '\\(', '\\%[', '[', 'a', '', '\\{', 1, -1, 0 }
local function histories(state)
  for _, name in ipairs(names) do
    for _, pattern in ipairs(patterns) do
      vim.v.errmsg = ''
      row(state, name, pattern, pcall(fn.histdel, name, pattern))
      row(vim.v.errmsg, fn.histnr(name))
    end
  end
end
histories('no history')
fn.histadd(':', 'foo')
fn.histdel(':')
histories('history without entries')
fn.histadd('/', 'foo')
histories('one entry')
fn.histadd(':', 'foo')
fn.histdel(':', 'foo')
histories('its last entry deleted by a pattern')

fn.writefile({ '1', '2', '3' }, 'X')
for _, open in ipairs({ 'new', 'enew', 'tabnew', 'vnew' }) do
  for _, set in ipairs({ '', 'bt=nofile', 'bt=nofile bh=hide nobl', 'bt=nofile bh=wipe', 'bt=nowrite', 'bt=acwrite', 'nobl', 'ul=-1', 'bt=nofile ur=0' }) do
    for _, edit in ipairs({ 'e X', 'e! X', 'e +2 X', 'e none', 'e' }) do
      vim.cmd('silent! ' .. open .. ' | silent! setl ' .. set)
      local ok, err = pcall(vim.cmd, 'silent ' .. edit)
      local tree = fn.undotree()
      row(open, set, edit, ok or err, tree.seq_last, tree.seq_cur, #tree.entries, vim.bo.modified)
      fn.setline(1, 'n')
      row(fn.undotree().seq_cur, fn.changenr())
      vim.cmd('silent! undo')
      row(fn.getline(1, '$'), fn.undotree().seq_cur)
      vim.cmd('silent! %bwipe! | set ur&')
    end
  end
end
fn.writefile(out, vim.env.OUT)
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT)
        try:
            done = subprocess.run(
                [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua", "+qa!"],
                cwd=home, env=editor_env(binary, home, OUT=str(home / "out")),
                stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=120,
            )  # fmt: skip
        except subprocess.TimeoutExpired:
            return ["the editor hangs"]
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-900:]}"
        return out.read_text(errors="replace").replace(str(home), "~").splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    with ThreadPoolExecutor(2) as pool:
        got, want = pool.map(run, (rvim, str(oracle_path())))
    assert len(want) > 1000, want[-1]
    failures = abs(len(got) - len(want))
    for ours, theirs in zip(got, want):
        if ours != theirs:
            failures += 1
            if failures <= 40:
                print(f"FAIL rvim {ours}\n     nvim {theirs}")
    print(f"nothing left to delete: {len(want)} rows, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
