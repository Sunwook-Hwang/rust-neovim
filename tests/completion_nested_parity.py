#!/usr/bin/env python3
"""A completion function that completes something itself, exactly as nvim 0.12.6.

While a -complete=customlist function runs, the command line already points to the state of the
completion that called it. The function asks for that state (getcmdcompltype(), getcmdcomplpat()),
completes other things (getcompletion(), a nested command line with <Tab>, input() with completion,
wildtrigger()), and the outer completion then goes on with its own matches. expand(), glob() and
globpath() run completions of their own; their results are compared as text and as lists.
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, oracle_path

PROBE = r"""
local result, order = {}, 0
local function put(key, value)
  order = order + 1
  result[('%04d %s'):format(order, key)] = vim.inspect(value)
end
local keys = function(text) return vim.api.nvim_replace_termcodes(text, true, false, true) end
_G.inner, _G.depth = 'none', 0
local function state()
  return { vim.fn.getcmdcompltype(), vim.fn.getcmdcomplpat(), vim.fn.getcmdline(), vim.fn.getcmdpos(), vim.fn.getcmdtype() }
end
local actions = {
  none = function() end,
  getcompletion = function() return vim.fn.getcompletion('edi', 'command') end,
  cmdline = function() return vim.fn.getcompletion('Outer a', 'cmdline') end,
  type = function() return vim.fn.getcompletiontype('set wildm') end,
  files = function() return { vim.fn.getcompletion('sub/', 'file'), vim.fn.glob('sub/*'), vim.fn.expand('*.txt', 0, 1) } end,
  normal = function() vim.cmd(keys([[silent! normal! :let g:seen = 'wildme<C-A>'<CR>]])) return vim.g.seen end,
  normal_wildcharm = function() vim.cmd(keys([[silent! normal! :Inner x<C-Z><C-Z><CR>]])) return vim.g.ran end,
  input = function() vim.fn.feedkeys(keys('<Tab><CR>'), 'ti') return vim.fn.input('name: ', 'sub/on', 'file') end,
  wildtrigger = function() return vim.fn.wildtrigger() end,
  info = function() return vim.fn.cmdcomplete_info() end,
  error = function() error('from the function') end,
}
function _G.Complete(arg, line, pos)
  _G.depth = _G.depth + 1
  put('call ' .. arg .. '|' .. line .. '|' .. pos, state())
  if _G.depth < 4 then
    local ok, value = pcall(actions[_G.inner])
    put('action ' .. _G.inner, { ok, ok and value or 'error', vim.v.errmsg })
  end
  put('after', state())
  _G.depth = _G.depth - 1
  return { 'alpha', 'alphabet', 'beta' }
end
vim.cmd([[
func Complete(a, l, p)
  return v:lua.Complete(a:a, a:l, a:p)
endfunc
func Text(a, l, p)
  return join(v:lua.Complete(a:a, a:l, a:p), "\n")
endfunc
command! -nargs=* -complete=customlist,Complete Outer let g:ran = <q-args>
command! -nargs=* -complete=custom,Text OuterText let g:ran = <q-args>
command! -nargs=* -complete=customlist,Complete Inner let g:ran = <q-args>
]])
local names = vim.tbl_keys(actions)
table.sort(names)
vim.o.wildcharm = 26
for _, options in ipairs({ 'full', 'longest:full,full', 'list:longest', 'noselect:full' }) do
  vim.o.wildmode = options
  for _, fuzzy in ipairs({ 'pum', 'pum,fuzzy', '' }) do
    vim.o.wildoptions = fuzzy
    for _, name in ipairs(names) do
      for _, command in ipairs({ 'Outer', 'OuterText' }) do
        for _, tail in ipairs({ ' <Tab>', ' al<Tab><Tab>', ' <Tab><C-P>', ' <C-A>', ' al<C-L>', ' <Tab><C-E>', ' <C-D>b<Tab>' }) do
          vim.v.errmsg, vim.g.ran, vim.g.seen = '', 'nothing', 'nothing'
          _G.inner, _G.depth = name, 0
          local ok = pcall(vim.fn.feedkeys, keys(':' .. command .. tail .. '<CR>'), 'tx')
          put(table.concat({ options, fuzzy, name, command, tail }, '|'), { ok, vim.g.ran, vim.v.errmsg })
        end
      end
    end
  end
end
_G.inner = 'getcompletion'
put('getcompletion', { vim.fn.getcompletion('Outer a', 'cmdline'), vim.fn.getcompletion('', 'customlist,Complete') })
for _, ignore in ipairs({ false, true }) do
  vim.o.wildignorecase, vim.o.wildignore = ignore, ignore and '*.bak' or ''
  for _, pattern in ipairs({ '*', '*.txt', 'SUB/*', 'sub/*', 'none*', 'none', '', '{one,two}.txt', '`echo one.txt two.txt`', '[', '~', '$HOME', '$NOVAR/x', 'a b*', '한글*', 'sub/**', '%', '#', '<cword>', '**/one*' }) do
    for _, args in ipairs({ {}, { 0 }, { 1 }, { 0, 0 }, { 0, 1 }, { 1, 1 }, { 0, 1, 1 }, { {}, 1 }, { 0, {} } }) do
      for _, name in ipairs({ 'glob', 'expand' }) do
        if not (name == 'expand' and #args > 2) then
          vim.v.errmsg = ''
          local ok, value = pcall(vim.fn[name], pattern, unpack(args))
          put(name .. ' ' .. pattern .. vim.inspect(args), { ok, value, vim.v.errmsg })
        end
      end
    end
    put('globpath ' .. pattern, { pcall(vim.fn.globpath, '.,sub', pattern, 0, 1) })
  end
end
for _, command in ipairs({ 'helptags nosuch', 'helptags su*', 'edit *.txt', 'edit on*', 'edit none*', 'edit ++ff=dos on*' }) do
  vim.v.errmsg = ''
  local ok, message = pcall(vim.cmd, command)
  put(command, { ok, (tostring(message):gsub('^.-Vim', 'Vim')), vim.fn.bufname(), vim.bo.fileformat })
end
vim.fn.writefile({ vim.json.encode(result) }, 'RESULT')
vim.cmd('qall!')
"""


def run(binary: str) -> dict[str, str]:
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory).resolve()
        work = home / "work"
        (work / "sub" / "deep").mkdir(parents=True)
        for name in ("one.txt", "two.txt", "one.bak", "a b.txt", "한글.txt", "sub/one.txt", "sub/only.txt", "sub/deep/one.c"):
            (work / name).write_text("*tag-in-file* text\n")
        probe = home / "probe.lua"
        probe.write_text(PROBE)
        done = subprocess.run(
            [binary, "--headless", "-n", "--clean", "-S", str(probe)],
            cwd=work, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=120,
        )
        output = work / "RESULT"
        assert output.exists(), f"{binary}: rc={done.returncode} {done.stderr[-600:]!r}"
        return json.loads(output.read_text().replace(str(home), "HOME"))


def main() -> int:
    expected, actual = run(oracle_path()), run(str(Path(sys.argv[1]).resolve()))
    keys = sorted(expected.keys() | actual.keys())
    wrong = [key for key in keys if expected.get(key) != actual.get(key)]
    for key in wrong[:8]:
        print(f"{key}\n  nvim: {expected.get(key)!r}\n  rvim: {actual.get(key)!r}")
    assert len(expected) > 5000, len(expected)
    print(f"{'FAIL' if wrong else 'PASS'} completion_nested_parity ({len(keys)} records, {len(wrong)} differ)")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
