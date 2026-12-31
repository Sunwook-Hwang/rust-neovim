#!/usr/bin/env python3
"""Every command that runs autocommands gives them the match, file and buffer of nvim.

One callback listens to all events, so the order of the events is compared too. The commands enter,
rename, write, hide and delete buffers, also when an autocommand deletes the buffer in the middle, and
the events that are not about a buffer are run: shell commands, sourced files, colour schemes, spell
files, quickfix windows, sessions, directories, terminals, messages and undefined names.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local api, fn = vim.api, vim.fn
local out, on = {}, true
local home = fn.getcwd()
local function short(text) return (tostring(text or ''):gsub(vim.pesc(home), '.'):gsub(vim.pesc(vim.env.VIMRUNTIME), '$VIMRUNTIME'):gsub('%d+ seconds? ago', 'ago'):gsub('term://.-//%d+:', 'term://')) end
local function add(...) out[#out + 1] = vim.inspect({ ... }, { newline = ' ', indent = '' }) end
api.nvim_create_autocmd('VimLeave', { callback = function() on = false fn.writefile(out, home .. '/out') end })
-- the plugin of nvim asks whether to download the spell file
vim.cmd("autocmd! nvim.spellfile")
-- timers and redraws run these at times that are not fixed
local skip = { SafeState = 1, CursorHold = 1, CursorHoldI = 1, WinScrolled = 1, WinResized = 1, CursorMoved = 1, TermRequest = 1, VimLeave = 1 }
for _, name in ipairs(fn.getcompletion('', 'event')) do
  if not skip[name] and not name:find('Cmd$') then
    api.nvim_create_autocmd(name, { callback = function(ev)
      if on then
        local keys = {}
        if type(ev.data) == 'table' then keys = vim.tbl_keys(ev.data) table.sort(keys) end
        add(ev.event, short(ev.match), short(ev.file), ev.buf, fn.expand('<abuf>'), short(fn.expand('<amatch>')), fn.bufnr(), keys)
      end
    end })
  end
end
local function ex(cmd)
  add('----', cmd)
  local ok, res = pcall(api.nvim_exec2, cmd, { output = true })
  add(ok, ok and short(res.output) or short(res:match('Vim.*') or res))
end
local function call(tag, f, ...)
  add('----', tag)
  local ok, res = pcall(f, ...)
  add(ok, type(res) == 'number' and res or ok or short(res))
end
for name, text in pairs({ ['a.txt'] = 'a', ['b.txt'] = 'b', ['c.vim'] = 'let g:c = 1', ['d.lua'] = 'x = 1' }) do fn.writefile({ text }, name) end
fn.mkdir('sub')
fn.mkdir('rt/colors', 'p')
fn.writefile({ 'let g:colors_name = "mine"' }, 'rt/colors/mine.vim')
vim.opt.runtimepath:prepend(home .. '/rt')

for _, cmd in ipairs({
  'edit a.txt', 'file new-name.txt', 'write! | edit a.txt', 'saveas! saved.txt', 'split b.txt', 'file', '0file', 'update',
  'hide', 'edit! a.txt', 'setlocal bufhidden=wipe | edit b.txt', 'badd listed.txt | buffer listed.txt', 'bdelete', 'bunload! | edit b.txt',
  'args a.txt b.txt | wnext! | wprevious!', 'silent argdo edit', 'tabnew a.txt', 'tabedit | tabclose', 'tab split | tabonly', 'keepalt edit b.txt',
  'silent !true', 'silent 1!cat', 'silent %!false', 'silent write !cat', 'silent read !echo x', 'silent undo',
  'source c.vim', 'source d.lua', 'source none.vim', 'runtime none.vim', 'colorscheme mine', 'colorscheme none', 'syntax on | set syntax=vim', 'setfiletype vim',
  'cd sub', 'cd -', 'lcd sub', 'tcd ..', 'cd none', 'mksession! s.vim', 'doautocmd User Mine', 'doautocmd BufEnter some.txt', 'doautoall User Mine',
  'cexpr ["a.txt:1:x"] | copen', 'cclose', 'lexpr ["a.txt:1:y"] | lopen | lclose', 'vimgrep /a/ a.txt', 'helpgrep nothing-of-this',
  'Undefined arg', 'silent! Undefined arg', 'call Undefined_function()', 'call s:nope()', 'set spell spelllang=xx', 'set nospell spelllang=en',
  'normal! ix', 'normal! :\27', 'normal! v\27', 'normal! yy', 'recover a.txt', 'setlocal readonly | normal! ix', 'set noreadonly',
  'quit', 'edit a.txt | close', 'new | only', 'enew! | file x | wincmd n | wincmd c', 'bwipeout! | edit b.txt', 'normal! \7',
}) do ex(cmd) end

-- the buffer goes away while its events run
for _, event in ipairs({ 'BufLeave', 'BufWinLeave', 'BufHidden', 'BufUnload', 'BufDelete', 'BufWipeout', 'BufAdd', 'BufNew', 'BufFilePre', 'BufFilePost', 'QuitPre' }) do
  ex('silent! only! | edit! b.txt | split a.txt')
  local id = api.nvim_create_autocmd(event, { once = true, callback = function(ev) pcall(vim.cmd, 'bwipeout! ' .. ev.buf) end })
  for _, cmd in ipairs({ 'badd e-' .. event, 'edit c.vim', 'file f-' .. event, 'split | quit', 'bdelete', 'new', 'wall!' }) do ex(cmd) end
  pcall(api.nvim_del_autocmd, id)
end

ex('silent! only! | enew!')
call('create_buf', api.nvim_create_buf, true, false)
call('scratch', api.nvim_create_buf, false, true)
call('open_win', api.nvim_open_win, api.nvim_create_buf(true, true), true, { relative = 'editor', row = 1, col = 1, width = 5, height = 2 })
call('open_win noautocmd', api.nvim_open_win, 0, false, { relative = 'editor', row = 1, col = 1, width = 5, height = 2, noautocmd = true })
call('split', api.nvim_open_win, 0, false, { split = 'left' })
for _, opts in ipairs({ {}, { buffer = 0 }, { pattern = 'x.txt' }, { pattern = { 'one', 'two' }, data = { k = 1 } }, { buffer = 0, modeline = false } }) do
  call('exec BufEnter', api.nvim_exec_autocmds, 'BufEnter', opts)
  call('exec User', api.nvim_exec_autocmds, { 'User', 'FileType' }, opts)
end
api.nvim_create_augroup('Mine', {})
call('exec group', api.nvim_exec_autocmds, 'User', { group = 'Mine', pattern = 'p' })
call('api cmd', api.nvim_cmd, { cmd = 'NotThere', args = { 'x' } }, {})
call('echo progress', api.nvim_echo, { { 'half' } }, true, { kind = 'progress', title = 't', status = 'running', percent = 50, source = 'me' })
call('diagnostic', vim.diagnostic.set, api.nvim_create_namespace('d'), 0, { { lnum = 0, col = 0, message = 'm' } })
call('autocmd defines what is missing', function()
  api.nvim_create_autocmd('FuncUndefined', { pattern = 'Late', once = true, command = 'function Late() \n return 7 \n endfunction' })
  api.nvim_create_autocmd('CmdUndefined', { pattern = 'LateCommand', once = true, command = 'command LateCommand let g:late = 8' })
  vim.cmd('LateCommand')
  return fn.Late() + vim.g.late
end)

ex('enew!')
local done = false
call('terminal', fn.jobstart, { 'true' }, { term = true, on_exit = function() done = true end })
vim.wait(5000, function() return done end)
vim.wait(50)
ex('silent! bwipeout!')
ex('edit a.txt | split b.txt')
vim.cmd('qall!')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "s.lua").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.lua", "-c", "cquit"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text(errors="replace").splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    bad = [i for i in range(max(len(want), len(got))) if want[i : i + 1] != got[i : i + 1]]
    if bad:
        first = bad[0]
        for label, rows in (("nvim", want), ("rvim", got)):
            print(f"{label}:", *rows[max(first - 4, 0) : first + 4], sep="\n  ")
        print(f"autocmd_context_parity: differs from row {first} ({len(got)} rows, nvim {len(want)})")
        return 1
    assert len(want) > 800, f"only {len(want)} rows"
    print(f"autocmd_context_parity: {len(want)} rows equal")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
