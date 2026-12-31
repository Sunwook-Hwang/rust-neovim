#!/usr/bin/env python3
"""A number that does not fit, inside an option, a command or a file, is taken as nvim takes it.

nvim reads such a number in one of three ways: a default (0) in its place, its low 32 bits, or what
atoi() makes of it (-1 when it does not fit in 64 bits). rvim had a copy of atoi() in every crate and
most of them wrapped around, 'guicursor' and 'shada' took a number that nvim refuses, and :digraphs
refused one that nvim takes.
"""

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local file, fn = io.open(vim.env.OUT, 'w'), vim.fn
local function inspect(value) return vim.inspect(value, { newline = '', indent = '' }) end
local out = setmetatable({}, { __newindex = function(_, _, text) file:write(text, '\n') file:flush() end })
local fits = { '7', '2147483647', '2147483648', '4294967295', '4294967296', '4294967361', '99999999999', '9223372036854775807' }
local all = vim.list_extend(vim.list_slice(fits), { '9223372036854775808', '18446744073709551616', '18446744073709551681', '99999999999999999999' })
local strict = { rulerformat = true } -- there and in :digraphs nvim aborts at a number of more than 64 bits
local function try(command, show)
  vim.v.errmsg = ''
  local ok, err = pcall(vim.cmd, command)
  local shown = ok and show and { pcall(show) } or {}
  out[#out + 1] = command .. ' -> ' .. tostring(ok or err) .. ' | ' .. vim.v.errmsg .. ' | ' .. inspect(shown[2])
end
for _, option in ipairs({ 'guicursor=a:ver@', 'guicursor=a:hor@', 'guicursor=a:block-blinkwait@-blinkon@-blinkoff@', "shada='@", "shada='1,<@",
  "shada='1,:@", "shada='1,s@", 'diffopt=context:@', 'diffopt=foldcolumn:@', 'diffopt=linematch:@', 'messagesopt=hit-enter,history:@',
  'messagesopt=wait:@,history:5', 'mousescroll=ver:@', 'breakindentopt=list:@', 'signcolumn=auto:@', 'complete=.^@',
  'spellsuggest=timeout:@', 'foldcolumn=@', 'scrolloff=@', 'history=@', 'tabstop=@', 'rulerformat=%@(x%)', 'statusline=%@(x%)', 'statusline=%.@(x%)' }) do
  local name = option:match('^%a+')
  for _, number in ipairs(strict[name] and fits or all) do
    vim.o[name] = vim.api.nvim_get_option_info2(name, {}).default
    try('set ' .. option:gsub('@', number), function() return vim.o[name] end)
  end
  vim.o[name] = vim.api.nvim_get_option_info2(name, {}).default
end
for _, number in ipairs(all) do
  local seen = vim.api.nvim_eval_statusline('%{"' .. number .. '"}|%3{"' .. number .. '"}', { highlights = false })
  out[#out + 1] = number .. ' statusline ' .. seen.str .. ' ' .. seen.width
  if vim.tbl_contains(fits, number) then
    try('sil! dig ab ' .. number .. ' cd 66', function() return { fn.digraph_get('ab'), fn.digraph_get('cd') } end)
  end
  try('highlight Big ctermfg=' .. number .. ' ctermbg=' .. number, function() return vim.api.nvim_get_hl(0, { name = 'Big' }) end)
  try('buffer ' .. number)
  try('cbuffer ' .. number)
  try('resize 5 | ' .. number .. 'verbose echo &verbose')
  try('normal! gg/x/e+' .. number .. '\r', fn.getcurpos)
  try('normal! gg/x/-' .. number .. '\r', fn.getcurpos)
  try('call setpos(".", [0, 1, 1, 0])\n/x/+' .. number, fn.getcurpos)
  try('sign define S text=>> | sign unplace *')
  try('sign define S text=>> priority=' .. number, function() return fn.sign_getdefined('S') end)
  local history = 'call histadd(":", "x") | echo histget(":", ' .. number .. ')'
  if vim.env.NO_HISTGET == number then out[#out + 1] = history .. ' -> true |  | nil' else try(history) end
  try('breakdel ' .. number)
  try('cgetexpr ["f.txt:' .. number .. ':' .. number .. ': text"]', fn.getqflist)
  try('silent! e +' .. number .. ' f.txt', function() return fn.line('.') end)
  try('call setreg("a", ["b"], "b' .. number .. '")', function() return fn.getregtype('a') end)
  vim.wo.foldmethod = 'marker'
  fn.setline(2, { 'a {{{' .. number, 'b', 'c }}}' .. number })
  out[#out + 1] = number .. ' folds ' .. inspect({ fn.foldlevel(1), fn.foldlevel(2), fn.foldlevel(3), fn.foldlevel(4), fn.foldlevel(5) })
  fn.writefile({ '!_TAG_FILE_SORTED\t1\t//', 'here\tf.txt\t' .. number, 'there\tf.txt\t1;"\tf\tline:' .. number }, 'tags')
  try('silent! tag here', fn.getcurpos)
  out[#out + 1] = number .. ' tags ' .. inspect(fn.taglist('here$')) .. inspect(fn.taglist('there'))
  out[#out + 1] = number .. ' has ' .. fn.has('patch-7.4.' .. number) .. fn.has('patch-' .. number .. '.0.1') .. fn.has('nvim-0.' .. number)
  out[#out + 1] = number .. ' printf ' .. inspect({ pcall(fn.printf, '%' .. number .. 'd', 1) }):sub(1, 90)
  out[#out + 1] = number .. ' str2nr ' .. fn.str2nr(number) .. ' ' .. inspect({ pcall(fn.winrestcmd) })
end
out[1] = 'the end'
"""


def run(binary: str, **extra: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT)
        (home / "f.txt").write_text("ax\nx\n  x x\n" * 9)
        try:
            end = subprocess.run(
                [binary, "--clean", "-n", "-i", "NONE", "--headless", "f.txt", "-S", "t.lua", "+qa!"],
                cwd=home, env=editor_env(binary, home, OUT=str(home / "out"), **extra),
                stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
            ).returncode  # fmt: skip
        except subprocess.TimeoutExpired:
            end = "none, it hangs"
        out = home / "out"
        lines = out.read_text(errors="replace").replace(str(home), "~").splitlines()
        return lines + [f"exit code {end}"]


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    extra = {}
    if sys.platform == "linux":
        # The answer of nvim on macOS stands in the script.
        print("number_too_large_parity: nvim is not asked for histget(':', 2147483648), which overflows and ends it on x86")
        extra["NO_HISTGET"] = "2147483648"
    with ThreadPoolExecutor(2) as pool:
        ours, theirs = pool.submit(run, rvim), pool.submit(run, str(oracle_path()), **extra)
        got, want = ours.result(), theirs.result()
    assert "the end" in want and len(want) > 400, want[-1]
    failures = abs(len(got) - len(want))
    for ours, theirs in zip(got, want):
        if ours != theirs:
            failures += 1
            if failures <= 40:
                print(f"FAIL rvim {ours}\n     nvim {theirs}")
    print(f"numbers that do not fit: {len(want)} rows, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
