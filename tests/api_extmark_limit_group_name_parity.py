#!/usr/bin/env python3
"""Errors of nvim_buf_get_extmarks() with limit=0 and of unknown augroups (pinned nvim 0.12.6).

limit=0 returns nothing, but only after 'type' was checked and before the positions are. An
unknown group id has no name, and nvim prints that as "[NULL]". Also what nvim_get_autocmds(),
exists('#...'), 'eventignore' and the MarkSet event give.
"""

import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

SCRIPT = r"""
local out = {}
local function add(name, ...)
  out[#out + 1] = name .. ' ' .. vim.inspect({ pcall(...) }):gsub('%s+', ' '):gsub("[^ \"']*/case%.lua:%d+: ", '')
end
local api = vim.api
local ns = api.nvim_create_namespace('x')
api.nvim_buf_set_lines(0, 0, -1, true, { 'one', 'two' })
api.nvim_buf_set_extmark(0, ns, 0, 0, {})
api.nvim_buf_set_extmark(0, ns, 1, 0, { sign_text = 'x' })
for _, range in ipairs({ { 0, -1 }, { -1, 0 }, { 'x', -1 }, { 0, 'x' }, { { 99, 99 }, -1 } }) do
  for _, limit in ipairs({ 0, 1, -1, -2 }) do
    for _, kind in ipairs({ false, 'bad', '', 'sign', 'virt_text' }) do
      for _, overlap in ipairs({ false, true }) do
        local opts = { limit = limit, type = kind or nil, overlap = overlap }
        add(vim.inspect({ range, opts }):gsub('%s+', ' '), api.nvim_buf_get_extmarks, 0, ns, range[1], range[2], opts)
      end
    end
  end
end
add('namespace', api.nvim_buf_get_extmarks, 0, 9999, 0, -1, { limit = 0, type = 'bad' })
add('buffer', api.nvim_buf_get_extmarks, 99, ns, 0, -1, { limit = 0, type = 'bad' })
add('option', api.nvim_buf_get_extmarks, 0, ns, 0, -1, { limit = 0, bad = 1 })
for _, group in ipairs({ 'nogroup', '', 999, 0, -1 }) do
  add('exec', api.nvim_exec_autocmds, 'BufEnter', { group = group })
  add('get', api.nvim_get_autocmds, { group = group })
  add('clear', api.nvim_clear_autocmds, { group = group, event = 'BufEnter' })
  add('create', api.nvim_create_autocmd, 'BufEnter', { group = group, command = 'x' })
  add('delete name', api.nvim_del_augroup_by_name, tostring(group))
  if type(group) == 'number' then add('delete id', api.nvim_del_augroup_by_id, group) end
end
local gone = api.nvim_create_augroup('gone', {})
add('delete once', api.nvim_del_augroup_by_id, gone)
add('delete twice', api.nvim_del_augroup_by_id, gone)
local used = api.nvim_create_augroup('used', {})
api.nvim_create_autocmd('User', { group = used, command = 'echo 1' })
add('delete used', api.nvim_del_augroup_by_id, used)
add('delete used twice', api.nvim_del_augroup_by_id, used)
-- A name ends at its first NUL.
api.nvim_create_augroup('cut', {})
add('delete cut', api.nvim_del_augroup_by_name, 'cut\0tail')
add('delete cut twice', api.nvim_del_augroup_by_name, 'cut')
for _, command in ipairs({ 'autocmd! nogroup BufEnter', 'augroup! nogroup', 'doautocmd nogroup BufEnter', 'augroup! end' }) do
  add(command, vim.cmd, command)
end
-- What a list shows of an autocommand, and what a pattern, a group or an id leaves of it.
local lists = api.nvim_create_augroup('lists', {})
vim.cmd([[
function! Named()
endfunction
augroup lists
autocmd User one,two* ++once echo 1
autocmd User <buffer> echo 2
augroup END
]])
local first = api.nvim_create_autocmd({ 'User', 'BufEnter' }, { group = lists, pattern = { 'a,b', '*.{c,h}' }, command = '', desc = '' })
api.nvim_create_autocmd('User', { group = 'lists', pattern = 'f', callback = 'Named', desc = 'a\0b' })
api.nvim_create_autocmd('User', { pattern = 'nogroup', command = 'echo\0 3', nested = true })
api.nvim_create_autocmd('User', { group = lists, buffer = 0, once = true, callback = function() end })
local function shown(name, opts)
  local ok, rows = pcall(api.nvim_get_autocmds, opts)
  for _, row in ipairs(ok and rows or {}) do
    row.id = row.id and row.id - first
    row.group = row.group and row.group - lists
    if type(row.callback) == 'function' then row.callback = 'a function' end
  end
  add('list ' .. name, function() return ok, rows end)
end
shown('group', { group = lists })
shown('group name', { group = 'lists', event = 'User' })
shown('id', { id = first })
shown('no id', { id = 987654 })
shown('pattern', { event = 'User', pattern = { 'a', 'nogroup', 'none' } })
shown('one pattern', { event = 'BufEnter', pattern = '*.{c,h}' })
shown('buffer', { event = 'User', buffer = 0 })
shown('buffer pattern', { event = 'User', pattern = '<buffer>' })
shown('bad event', { event = 'NoEvent' })
for _, query in ipairs({ '##User', '##NoEvent', '##', '#lists', '#lists#User', '#lists#User#one', '#User#<buffer>', '#User#three', '#nogroup#User', '#' }) do
  add('exists ' .. query, vim.fn.exists, query)
end
add('clear pattern', api.nvim_clear_autocmds, { group = lists, event = 'User', pattern = { 'one', 'b' } })
shown('after clear', { group = lists })
vim.cmd('augroup! lists')
shown('group is deleted', { event = 'User' })
for _, value in ipairs({ 'all', 'all,-User', 'User,NoEvent', 'WinEnter', '-', ',' }) do
  add('eventignore ' .. value, function() vim.o.eventignore = value return vim.o.eventignore end)
  add('eventignorewin ' .. value, function() vim.wo.eventignorewin = value return vim.wo.eventignorewin end)
end
vim.o.eventignore = ''
vim.wo.eventignorewin = ''
-- MarkSet waits for the main loop, and does not run for a buffer that is gone by then.
local marks = {}
api.nvim_create_autocmd('MarkSet', { callback = function(ev)
  marks[#marks + 1] = { ev.event, ev.match, ev.file ~= nil, ev.buf, ev.data, vim.v.event }
end })
local other = api.nvim_create_buf(true, false)
api.nvim_buf_set_mark(other, 'c', 1, 0, {})
api.nvim_buf_set_mark(0, 'b', 2, 1, {})
api.nvim_buf_delete(other, { force = true })
vim.wait(100, function() return false end)
add('MarkSet', function() return marks end)
vim.fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""


def run(binary: Path, home: Path) -> list[str]:
    home.mkdir()
    script = home / "case.lua"
    script.write_text(SCRIPT)
    out = home / "out.txt"
    env = dict(os.environ, OUT=str(out), HOME=str(home), NVIM_LOG_FILE=os.devnull)
    env.pop("VIMRUNTIME", None)
    if binary != ORACLE:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    proc = subprocess.run(
        [str(binary), "-u", "NONE", "-i", "NONE", "-n", "--headless", "-S", "case.lua"],
        cwd=home, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60,
    )
    if not out.is_file():
        return [f"no result: rc={proc.returncode} {proc.stderr[-400:]}"]
    return out.read_text().replace(str(home), "<home>").splitlines()


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve()
    if not ORACLE.is_file():
        print(f"FAIL: nvim 0.12.6 not found at {ORACLE}", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="extmark-limit-") as tmp:
        root = Path(tmp).resolve()
        got = run(binary, root / "rvim")
        want = run(ORACLE, root / "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if bad or len(got) != len(want):
        print(f"[FAIL] {len(bad)} of {len(want)} differ ({len(got)} rows from rvim)")
        for g, w in bad[:40]:
            print(f"  rvim {g}\n  nvim {w}")
        return 1
    print(f"api_extmark_limit_group_name_parity: {len(want)}/{len(want)} match")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
