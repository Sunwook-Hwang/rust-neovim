#!/usr/bin/env python3
"""Every option x every way to set it, against official nvim.

For each option: `:set`, `:setlocal` and `:setglobal` with set, reset, invert, add, `&`, `<`, `?`, an
invalid value and a value of the wrong type, then `nvim_set_option_value` with and without a scope
and with nil. After each step the row holds the error text or the output, the global and the local
value, and `nvim_get_option_info2` (type, scope, default, was_set, last_set_*). The values come from
`:set opt=<Tab>`, which is compared as well. Then the names of keys: as the value of 'wildchar' and
'wildcharm' in `:set`, completion and `:mkvimrc`, and from keytrans().

All file names are relative, so what 'verbosefile', 'directory', .. write lands in the scratch
directory both editors run in.

Usage: option_operations_parity.py [RVI_BINARY]
"""
# mode: Lua startup (--clean -u NONE)
import os
import re
import subprocess
import sys

from _editor_env import ROOT, editor_env, oracle_path, same_directory

PROBE = r"""
local api, rows = vim.api, {}
local cwd = vim.fn.getcwd()

local function text(value)
  return (vim.inspect(value, { newline = '', indent = '' }))
end

local function value(name, scope)
  local ok, got = pcall(api.nvim_get_option_value, name, { scope = scope })
  return ok and text(got) or 'error ' .. got
end

local function info(name, opts)
  local ok, got = pcall(api.nvim_get_option_info2, name, opts)
  if not ok then
    return 'error ' .. got
  end
  local last = { got.was_set, got.last_set_sid, got.last_set_linenr, got.last_set_chan }
  return text({ last, got.type, got.scope, got.global_local, got.default, got.shortname,
    got.commalist, got.flaglist, got.allows_duplicates })
end

local function record(name, step, fn, ...)
  local ok, got = pcall(fn, ...)
  rows[#rows + 1] = table.concat({
    name, step, ok and 'ok ' .. text(got) or 'error ' .. tostring(got),
    'g ' .. value(name, 'global'), 'l ' .. value(name, 'local'), 'e ' .. value(name),
    info(name, {}), 'g ' .. info(name, { scope = 'global' }), 'l ' .. info(name, { scope = 'local' }),
  }, ' | ')
end

local function ex(command)
  return api.nvim_exec2(command, { output = true }).output
end

local function steps_of(name, kind, values)
  if kind == 'boolean' then
    return { name, 'no' .. name, 'inv' .. name, name .. '!', name .. '=1', name .. ':no' }
  end
  local steps = { 'no' .. name, 'inv' .. name, name .. '!' }
  for _, given in ipairs(values) do
    given = vim.fn.escape(tostring(given), ' \\|"')
    for _, operator in ipairs({ '=', '+=', '^=', '-=' }) do
      steps[#steps + 1] = name .. operator .. given
    end
  end
  return steps
end

for name, facts in vim.spairs(api.nvim_get_all_options_info()) do
  local values = { true, false }
  if facts.type == 'number' then
    values = { facts.default + 1, 0, 1, -1, 'x', '' }
  elseif facts.type == 'string' then
    -- The lists of these come from the files of the runtime.
    local listed = {}
    if not vim.tbl_contains({ 'filetype', 'syntax', 'keymap' }, name) then
      listed = vim.fn.getcompletion('set ' .. name .. '=', 'cmdline')
      rows[#rows + 1] = name .. ' | completion | ' .. text(listed)
    end
    values = { listed[1] or 'en', 'zz_bad', '', 'a,b', 'a:1', listed[#listed] }
  end
  for _, command in ipairs({ 'set', 'setlocal', 'setglobal' }) do
    record(name, 'start', ex, 'set ' .. name .. '&')
    for _, step in ipairs(steps_of(name, facts.type, values)) do
      record(name, command .. ' ' .. step, ex, command .. ' ' .. step)
      record(name, command .. '?', ex, command .. ' ' .. name .. '?')
    end
    for _, step in ipairs({ '<', '&', '&vi', '&vim', '&x', '<' }) do
      record(name, command .. ' ' .. name .. step, ex, command .. ' ' .. name .. step)
    end
  end
  for _, scope in ipairs({ 'both', 'local', 'global' }) do
    local opts = scope ~= 'both' and { scope = scope } or {}
    record(name, 'start', ex, 'set ' .. name .. '&')
    for _, given in ipairs(vim.list_extend({ true, 7, 'word' }, values)) do
      record(name, scope .. ' = ' .. text(given), api.nvim_set_option_value, name, given, opts)
    end
    if scope ~= 'both' then
      record(name, scope .. ' = nil', api.nvim_set_option_value, name, nil, opts)
    end
  end
  record(name, 'end', ex, 'set ' .. name .. '&')
  record(name, 'end', ex, 'setglobal ' .. name .. '&')
end
-- The name of a key as the value of an option: a code with a byte that is 0 has a name that ends there.
for _, name in ipairs({ 'wildchar', 'wildcharm' }) do
  for _, code in ipairs({ -1, -2, -256, -257, -27499, -12651, -65536, 1, 9, 27, 32, 65, 127, 128, 255, 12354 }) do
    record(name, 'set =' .. code, ex, 'set ' .. name .. '=' .. code)
    record(name, 'set ?', ex, 'verbose set ' .. name .. '?')
    rows[#rows + 1] = name .. ' | completion | ' .. text(vim.fn.getcompletion('set ' .. name .. '=', 'cmdline'))
    ex('mkvimrc! keys.vim')
    for line in io.lines('keys.vim') do
      if line:find(name .. '=', 1, true) then
        rows[#rows + 1] = name .. ' | mkvimrc | ' .. text(line)
      end
    end
  end
  ex('set ' .. name .. '&')
end
for first = 1, 255, 2 do
  for second = 1, 255, 9 do
    local keys = string.char(128, first, second)
    rows[#rows + 1] = 'keytrans | ' .. text(keys) .. ' | ' .. text(vim.fn.keytrans(keys))
  end
end
-- Terminal options have no row in the option table.
for _, line in ipairs({ 't_xx=', 't_xx=a', 't_xx+=', 't_xx-=', 'not_xx=', '<F5>=', '<F5>-=', 't_', 'no', 'inv', '' }) do
  rows[#rows + 1] = 'completion | ' .. line .. ' | ' .. text(vim.fn.getcompletion('set ' .. line, 'cmdline'))
end
-- Whole arguments: blanks, several items, where an item ends and what the message repeats of it.
for _, line in ipairs({
  'sw=3 ts=5', 'sw =3', 'sw += 3', 'sw+=2 ts-=1', 'sw=3x ts=9', 'sw=3 zz ts=9', 'sw=', 'sw', 'sw?', 'sw?x', 'sw x',
  'nosw', 'invsw', 'sw!', 'ai=1', 'ai!x', 'ai x', 'aix', 'noai!', 'invai', 'ai&', 'ai&vim', 'ai&vix', 'ai<', 'ai<x',
  'path=a\\ b,c ts=6', 'path+=,d', 'path=a\\\\ b', 'path= ts=7', 'path', 'kp= ts=8', 'kp=', 'kp=x ts=3', 'kp:man',
  'wc=<Tab> ts=4', 'wc=<C-E>', 'wc=<S-F1>', 'wc=<t_kb>', 'wc=<t_k', 'wc=<zz>', 'wc=<', 'wc=^', 'wc=^E ts=2', 'wc=^@',
  'wc=x', 'wc=xy', 'wc=0x9', 'wc=<char-65>', 'wc=<char-x>', 'cedit=', 'cedit=<C-Y>', 'cedit=x', 'cedit=<zz>', 'cedit=^F',
  't_xx=1 ts=5', '<t_xx>=1', '<zz>', '<', 'term=x', 'termx', 't_', '_x', '=3', 'all&', 'allx', 'mouse=zz ts=5',
  'spk=\1zz', 'fdm=zz', 'fcs=eob:ab', 'lcs=tab:x', 'arabic', 'arabic&', 'keymap=zz', 'sw=1  ', '\tsw=2',
}) do
  for _, command in ipairs({ 'set', 'setlocal', 'verbose set' }) do
    record('ts', command .. ' ' .. line, ex, command .. ' ' .. line)
    rows[#rows + 1] = 'state | ' .. text({ vim.o.sw, vim.o.wc, vim.o.kp, vim.o.path, vim.o.ai, vim.o.cedit })
  end
end
ex('set all&')
for _, line in ipairs({ 'vim: ts=3 sw=6:', 'vim:ts=4:zz:sw=7', 'vim: set fmr=\\:,\\:\\: sw=2: x', 'vim: set sw=9', 'vim: tw=x:' }) do
  api.nvim_buf_set_lines(0, 0, -1, true, { line })
  vim.o.modeline = true
  record('ts', line, ex, 'doautocmd BufRead | set modeline sw=1')
  record('sw', line, ex, 'write! modeline.txt | edit! modeline.txt')
  rows[#rows + 1] = 'modeline | ' .. text({ vim.o.sw, vim.o.ts, vim.o.fmr, vim.o.tw })
end
vim.fn.chdir(cwd)
vim.o.verbosefile = ''
vim.o.shadafile = 'NONE'
local out = assert(io.open(vim.env.PROBE_OUT, 'w'))
out:write(table.concat(rows, '\0'))
out:close()
vim.cmd('qall!')
"""


def rows(binary: str) -> list[str]:
    with same_directory() as home:
        work = home / "work"
        work.mkdir()
        probe, out = home / "probe.lua", home / "out"
        probe.write_text(PROBE)
        run = subprocess.run(
            [binary, "--clean", "-u", "NONE", "-i", "NONE", "--headless", "-S", str(probe)],
            # One runtime for both: its path is part of some defaults.
            env=editor_env(binary, home, PROBE_OUT=str(out), VIMRUNTIME=str(ROOT / "runtime")),
            cwd=work,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=600,
        )
        if run.returncode or not out.exists():
            sys.exit(f"{binary}: rc {run.returncode}\n{run.stderr[-2000:].decode(errors='replace')}")
        # 'runtimepath' and 'packpath' name the library directory of the binary.
        text = re.sub(r"/[^ ,']*/lib/nvim\b", "<lib>/nvim", out.read_text(errors="surrogateescape"))
        return text.split("\0")


def main() -> int:
    binary = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi")
    binary = os.path.abspath(binary)
    want, have = rows(oracle_path()), rows(binary)
    differ = [pair for pair in zip(want, have) if pair[0] != pair[1]]
    for nvim, rvim in differ[:10]:
        print(f"nvim {nvim}\nrvim {rvim}".encode(errors="replace").decode())
    print(f"option operations: {len(want)} rows, {len(differ)} differ")
    return int(bool(differ) or len(want) != len(have) or len(want) < 20000)


if __name__ == "__main__":
    sys.exit(main())
