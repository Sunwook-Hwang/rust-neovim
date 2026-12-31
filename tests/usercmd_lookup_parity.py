#!/usr/bin/env python3
"""Which user command a name stands for, and what its argument completes to, exactly as nvim 0.12.6.

Names that are full, abbreviated, ambiguous (in the buffer, globally, across both), followed by a
count or unknown, are looked up with exists(), executed, and completed; one command per -complete=
kind, incl. functions that fail; file and shell arguments with backquotes, $VAR and ~user.
The table itself: every attribute and its errors, replacing, deleting, names with a NUL, commands
that delete themselves or their buffer while they run.
"""
from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]

PROBE = r"""
local result = {}
local function record(key, run)
  vim.g.hit, vim.g.call, vim.v.errmsg = '', '', ''
  local ok, value = pcall(run)
  result[key] = vim.inspect({ ok, ok and value or tostring(value):gsub('^.-probe.lua:%d+: ', ''), vim.g.hit, vim.g.call, vim.v.errmsg })
end
vim.cmd([[
func ListOk(a, l, p)
  let g:call = string([a:a, a:l, a:p])
  return ['one', 'two', 'three']
endfunc
func ListBad(a, l, p)
  throw 'bad list'
endfunc
func ListNumber(a, l, p)
  return 3
endfunc
func TextOk(a, l, p)
  let g:call = string([a:a, a:l, a:p])
  return "one\ntwo\nthree"
endfunc
func TextMissing(a, l, p)
  return NoSuchFunction()
endfunc
]])
local globals = { 'Foo', 'Foobar', 'Foobaz', 'Unique', 'Long12', 'VeryLongCommandName', 'VeryLongCommandNamed', 'Shared', 'OnlyGlobal' }
local locals = { 'Fool', 'Shared', 'Sharp', 'Local', 'Unix', 'OnlyLocal', 'VeryLongCommandLocal' }
local names = { 'F', 'Fo', 'Foo', 'Foob', 'Foobar', 'Fool', 'Foo3', 'Foo12x', 'Foob3', 'U', 'Un', 'Uni', 'Unique', 'Unique5', 'L',
  'Lo', 'Long', 'Long1', 'Long12', 'Long123', 'Local7', 'S', 'Sh', 'Shar', 'Share', 'Shared', 'Shared2', 'Only', 'OnlyG', 'OnlyL2',
  'VeryLong', 'VeryLongC', 'VeryLongCommandN', 'VeryLongCommandName', 'VeryLongCommandName4', 'VeryLongCommandL', 'Zed', 'Zed9',
  'Many', 'Many1', 'ManyCommandsHere', 'ManyCommandsHereA', 'ManyCommandsHereAa', 'ManyCommandsHereZz', 'Foo*' }
local function lookup(stage)
  for _, name in ipairs(names) do
    for _, tail in ipairs({ '', ' ', ' x', '! x', '|se nu', ' se' }) do
      local key = stage .. '|' .. name .. tail
      record(key .. '|exists', function() return vim.fn.exists(':' .. name) end)
      record(key .. '|run', function() vim.cmd(name .. tail) end)
      record(key .. '|complete', function()
        return { vim.fn.getcompletion(name .. tail, 'cmdline'), vim.fn.getcompletiontype(name .. tail) }
      end)
      record(key .. '|fullcommand', function() return vim.fn.fullcommand(name) end)
    end
  end
end
local function define(flags, list)
  for i, name in ipairs(list) do
    local kind = ({ 'color', 'command', 'customlist,ListOk', 'custom,TextOk' })[i % 4 + 1]
    vim.cmd(('command! %s -bang -nargs=* -count -complete=%s %s let g:hit = "%s%s<count><bang><args>"'):format(flags, kind, name, flags, name))
  end
end
define('', globals)
lookup('global')
define('-buffer', locals)
lookup('both')
local many = {}
for i = 0, 25 do table.insert(many, 'ManyCommandsHere' .. string.char(65 + i) .. 'a') end
define('', many)
lookup('many')
vim.o.wildoptions = 'fuzzy'
lookup('fuzzy')
vim.o.wildoptions = 'pum,tagfile'
vim.o.ignorecase = true
lookup('ignorecase')
vim.o.ignorecase = false

for _, kind in ipairs(vim.fn.getcompletion('command -complete=', 'cmdline')) do
  local kinds = { kind }
  if kind:find('^custom') then
    kinds = { kind .. ',ListOk', kind .. ',ListBad', kind .. ',ListNumber', kind .. ',TextOk', kind .. ',TextMissing', kind .. ',NoSuch', kind }
  end
  for _, full in ipairs(kinds) do
    record('define ' .. full, function() vim.cmd('command! -nargs=* -complete=' .. full .. ' Kind let g:hit = "<args>"') end)
    for _, argument in ipairs({ '', 'a', 'one tw', 'x\\ y', '$HO', '~', '`a b', '|se nu' }) do
      record('kind ' .. full .. '|' .. argument, function()
        local line = 'Kind ' .. argument
        -- what these find depends on where the runtime files are, not on the command
        if full == 'help' or full == 'runtime' or full == 'scriptnames' then return vim.fn.getcompletiontype(line) end
        local found = vim.fn.getcompletion(line, 'cmdline')
        return { #found, found[1], found[#found], vim.fn.getcompletiontype(line) }
      end)
    end
  end
end
local arguments = { '', 'a', 'a b', ' a  b', 'a\\ b', '`a', '`a b', '`a` b', '`a` `b c', '`a|b', 'a|b', 'a"b', 'a`b', '$HOM', '$HOME', '$HOME/', '$HO-M',
  '$', 'x $HO', '~', '~roo', '~root', '~root/', '~/', 'e\204\129 \230\151\165', '\\', 'a\\', '\\\\ b', '"', '|', 'a\tb', '\204\129' }
for _, command in ipairs({ 'e ', 'e! ', '!', '!!', 'r !', 'w !', 'terminal ', 'cd ', 'set path=', 'Kind ', 'args ', 'sp +1 ' }) do
  for _, argument in ipairs(arguments) do
    record('file ' .. command .. argument, function()
      local found = vim.fn.getcompletion(command .. argument, 'cmdline')
      return { #found, found[1], vim.fn.getcompletiontype(command .. argument) }
    end)
  end
end
for _, argument in ipairs(arguments) do
  record('shellcmdline ' .. argument, function()
    local found = vim.fn.getcompletion(argument, 'shellcmdline')
    return { #found, found[1] }
  end)
end
-- the table: definitions that are refused, replaced, deleted, and deleted while they run
vim.cmd('comclear')
local function commands()
  local all = {}
  for scope, list in pairs({ global = vim.api.nvim_get_commands({}), buffer = vim.api.nvim_buf_get_commands(0, {}) }) do
    for name, command in pairs(list) do
      command.callback, command.preview = command.callback and 'function', command.preview and 'function'
      command.complete = type(command.complete) == 'function' and 'function' or command.complete
      command.script_id = nil
      all[scope .. ' ' .. name] = command
    end
  end
  return all
end
for _, line in ipairs({ 'command Tab echo 1', 'command Tab echo 2', 'command! Tab echo 3', 'command -buffer Tab echo 4', 'command -buffer Tab echo 5',
  'command Tac echo 1', 'command Taa echo 1', 'command Tabs echo <args>', 'command - Tad echo', 'command -bang', 'command -bang |', 'command lower echo',
  'command Next echo', 'command Ne echo', 'command Nextt echo', 'command Bad_Name echo', 'command 1 echo', 'command Tx|se nu',
  'command -complete=file Tae echo', 'command -nargs=1 -complete=nothing Tae echo 1', 'command -nargs=1 -complete=file,x Tae echo',
  'command -nargs=1 -complete=custom Tae echo', 'command -nargs=1 -complete=custom, Tae echo', 'command -nargs=1 -complete= Taz echo', 'command -nargs=1 -complete Taz echo',
  'command -nargs=1 -complete=customlist,A,b -complete=file Taf echo', 'command -nargs=2 Taz echo', 'command -nargs Taz echo', 'command -nargs=10 Taz echo',
  'command -range=5 Tag echo', 'command -range=5x Taz echo', 'command -range= Taz echo', 'command -range=% Tah echo', 'command -range=-3 Tai echo',
  'command -count Taj echo', 'command -count=7 Tak echo', 'command -count= Tal echo', 'command -count=7 -range=8 Taz echo', 'command -count=-4 Tam echo',
  'command -addr=tabs Tao echo', 'command -addr=lines Tap echo', 'command -addr Taz echo', 'command -addr=no\tTaz echo',
  'command -addr= Taz echo', 'command -zero Taz echo', 'command -BANG -Bar -reg -k Taq <lt>x<Esc><Nul>y', 'command -nargs=* -range -addr=other Tar echo',
  'delcommand', 'delcommand Nope', 'delcommand -buffer Nope', 'delcommand -buffer', 'delcommand -buffer Tabs', 'delcommand -buffer\t Tab', 'delcommand Tab', 'delcommand Tab' }) do
  record('table ' .. line, function() vim.cmd(line) end)
  record('shown ' .. line, function() return { vim.fn.execute('command'), vim.fn.execute('command T'), commands(), vim.fn.getcompletion('delcommand ', 'cmdline') } end)
end
for i, name in ipairs({ 'Api', 'Api\0x', 'Api\0x', 'api', '', 'A b' }) do
  record('api create ' .. i, function()
    vim.api.nvim_create_user_command(name, 'let g:hit = "' .. i .. '"', { nargs = '*', complete = 'customlist,ListOk', desc = 'text', addr = 'buffers' })
  end)
  record('api shown ' .. i, function() return { vim.fn.execute('command Api'), commands() } end)
end
for i, name in ipairs({ 'Api\0y', 'Api', 'Api', 'Nope' }) do
  record('api delete ' .. i, function() vim.api.nvim_del_user_command(name) end)
end
for i, options in ipairs({ { addr = 'nope x' }, { addr = 1 }, { complete = 'nope x', nargs = 1 }, { complete = 'custom', nargs = 1 }, { complete = 'file,x', nargs = 1 },
  { complete = 'file' }, { complete = 1, nargs = 1 }, { preview = 1 }, { force = false } }) do
  record('api options ' .. i, function() vim.api.nvim_create_user_command('Opt', 'echo\0x', options) end)
  record('api options shown ' .. i, function() return { vim.fn.execute('command Opt'), commands()['global Opt'] } end)
end
record('delete itself, Lua', function()
  vim.api.nvim_create_user_command('Self', function(args)
    vim.cmd('delcommand Self')
    collectgarbage()
    vim.g.call = args.name .. args.args
  end, { nargs = '*' })
  vim.cmd('Self a b')
  return vim.fn.exists(':Self')
end)
record('delete itself, text', function()
  vim.cmd('command -nargs=* Self delcommand Self | command Self let g:hit = 2')
  vim.cmd('Self a b')
  vim.cmd('Self')
end)
record('delete itself with its buffer', function()
  vim.cmd('new | command! -buffer Self bwipe! | let g:call = exists(":Self")')
  vim.cmd('Self')
end)
record('commands of a wiped buffer', function()
  vim.cmd('new | command -buffer Wiped let g:hit = 1')
  local buffer = vim.api.nvim_get_current_buf()
  vim.cmd('bwipe! | new')
  return { buffer == vim.api.nvim_get_current_buf(), vim.fn.exists(':Wiped'), pcall(vim.api.nvim_buf_get_commands, buffer, {}) }
end)
record('completion type', function()
  vim.keymap.set('c', '<F2>', function()
    vim.g.hit = vim.g.hit .. vim.inspect({ vim.fn.getcmdcompltype(), vim.fn.getcmdcomplpat() })
    return ''
  end, { expr = true })
  for _, kind in ipairs({ 'file', 'custom,TextOk', 'customlist,ListOk' }) do
    vim.cmd('command! -nargs=* -complete=' .. kind .. ' Kind echo')
    vim.api.nvim_feedkeys(vim.keycode(':Kind ab<F2><Esc>:zz<F2><Esc>'), 'xt', false)
  end
end)
io.open(os.getenv('OUT'), 'w'):write(vim.json.encode(result))
"""


def run(binary: str) -> dict:
    with tempfile.TemporaryDirectory(prefix="usercmd_lookup_") as tmp:
        home = Path(tmp).resolve()
        work = home / "w"
        (work / "bin").mkdir(parents=True)
        for name in ("aa.txt", "a b.txt", "b.lua"):
            (work / name).write_text("a\n")
        for name in ("aprog", "bprog"):
            (work / "bin" / name).write_text("#!/bin/sh\n")
            (work / "bin" / name).chmod(0o755)
        (home / "probe.lua").write_text(PROBE)
        out = home / "out.json"
        env = editor_env(binary, home, OUT=str(out), PATH=str(work / "bin"))
        proc = subprocess.run(
            [str(Path(binary).absolute()), "--clean", "--headless", "-n", "-S", str(home / "probe.lua"), "+qa!"],
            cwd=work, env=env, capture_output=True, text=True, errors="replace", timeout=240,
        )
        if not out.exists():
            raise SystemExit(f"FAIL: {binary}: no result\n{proc.stderr[-2000:]}")
        text = out.read_text(errors="surrogateescape").replace(str(home), "HOME")
        return json.loads(re.sub(r"/tmp/nvim\.\w+/\w+/", "TEMP/", text))


def main() -> int:
    binary = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi")
    want, got = run(str(oracle_path())), run(binary)
    keys = [key for key in want if want[key] != got.get(key)] + [key for key in got if key not in want]
    for key in keys[:15]:
        print(f"  {key!r}\n    nvim {want.get(key)}\n    rvim {got.get(key)}", file=sys.stderr)
    if keys:
        print(f"FAIL: usercmd_lookup_parity ({len(keys)} of {len(want)} cases differ)", file=sys.stderr)
        return 1
    print(f"PASS: usercmd_lookup_parity ({len(want)} cases)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
