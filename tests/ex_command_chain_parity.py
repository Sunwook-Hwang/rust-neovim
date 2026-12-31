#!/usr/bin/env python3
"""A line of many commands joined with | does what nvim does, in time linear in the number of commands (#554).

About 15 steps of the Ex command parser measured the whole rest of the line at every command. The
instructions for n and 4n commands are compared, so the load of the machine does not matter; a way to
run commands that is quadratic in nvim too may not grow faster than there.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim, without_time
from _work_meter import LUA_WORK, available

LUA = LUA_WORK + r"""
local cmd, fn, api, out = vim.cmd, vim.fn, vim.api, { text = {}, time = {} }
vim.o.more = false
cmd [==[
  function! F(...)
    let g:n += 1
    return a:0
  endfunction
  function! G() range
    let g:log += [[a:firstline, a:lastline]]
  endfunction
  command! -bar -nargs=* -range=% Bar let g:log += [[<line1>, <line2>, <q-args>]]
  command! -nargs=* NoBar let g:log += [<q-args>]
  command! -nargs=* -bang -register Reg let g:log += [[<q-reg>, <q-bang>, <q-args>]]
]==]
local lines = {
  'let g:a = 1|let g:b = "x|y"|let g:c = [1, "|", 3]|let g:log += [g:a, g:b, g:c]',
  "let [g:a, g:b; g:c] = [1, 2, 3, 4]|let g:log += [g:a, g:b, g:c]|let [g:a, g:b] = [1]|let g:log += [9]",
  'let g:a = 1 | let g:a += 2 | let g:a .= "z" | let g:log += [g:a] | unlet g:a | let g:log += [exists("g:a")]',
  'let g:a = |let g:log += ["after"]', 'let g:a = nope|let g:log += ["after"]', 'let 1x = 2|let g:log += ["after"]',
  'let [a;b;c] = [1]|let g:log += ["after"]', 'let [a b] = [1]|let g:log += ["after"]', 'let g:a 1|let g:log += ["after"]',
  'let g:a = 1 x|let g:log += ["after"]', 'let g:nope.x = 1|let g:log += ["after"]', 'const g:k = 1|const g:k = 2|unlet g:k',
  'let &ts = 3|let g:log += [&ts]|let @a = "r|s"|let g:log += [@a]|let $E = "v"|let g:log += [$E]',
  'let g:l = 1|lockvar g:l|let g:log += [islocked("g:l")]|unlockvar g:l|let g:log += [islocked("g:l")]', 'unlet g:nope|let g:log += [1]', 'unlet! g:nope|let g:log += [1]',
  'call F(1, "|")|call F()|let g:log += [g:n]', 'call F(|let g:log += [1]', 'call F() x|let g:log += [1]', 'call Nope()|let g:log += [1]',
  'echo 1 "a|b"|echo 2 | echon 3|echomsg "m"', 'echo 1 +|echo 2', 'execute "let g:log += [1]" "|let g:log += [2]"|let g:log += [3]',
  'if 1|let g:log += [1]|else|let g:log += [2]|endif|let g:log += [3]', 'if 0|let g:log += [1]|elseif 1|let g:log += [2]|endif',
  'let g:i = 0|while g:i < 4|let g:i += 1|if g:i == 2|continue|endif|let g:log += [g:i]|endwhile|let g:log += ["end"]',
  'for x in [1, 2, 3]|if x == 3|break|endif|let g:log += [x]|endfor|let g:log += ["end"]', 'for [x, y] in [[1, 2]]|let g:log += [x + y]|endfor',
  'try|throw "a|b"|catch /a|b/|let g:log += [v:exception]|finally|let g:log += ["f"]|endtry|let g:log += ["end"]',
  'try|call Nope()|catch|let g:log += [v:exception]|endtry', 'if 1|let g:log += [1]', 'endif|let g:log += [1]', 'while 1|break',
  'silent let g:log += [1]|silent! call Nope()|let g:log += [2]', 'sil! sil! let g:log += [1]|keepj keepm let g:log += [2]',
  'verbose let g:log += [&verbose]|2verbose let g:log += [&verbose]|let g:log += [&verbose]', '3tab let g:log += [1]|let g:log += [2]',
  'silentx|let g:log += [1]', 'normal! dd|let g:log += [1]', '1normal! x', '%s/a/b/|2s/b/c\\|d/g|let g:log += getline(1, "$")',
  's/a/x\\/|y/|let g:log += getline(1, "$")', 's?a?b\\??|s/b/&&/|let g:log += getline(1, "$")', '%s/a/\\="q|r"/|let g:log += getline(1, "$")', '&&|s|let g:log += getline(1, 2)',
  'g/a/s/a/b/|s/b/cc/|let g:log += [line(".")]', 'g/a/nope|let g:log += [1]', 'v/a/d|let g:log += [line("$")]', 'g!/zz/m0|1d',
  '2|let g:log += [line(".")]|$|let g:log += [line(".")]|1,2|let g:log += [line(".")]', '2,1d|let g:log += [1]', '9d|let g:log += [1]',
  "2;+1Bar a b \\| c|let g:log += [1]", 'Bar x " comment|let g:log += [1]', 'NoBar x|let g:log += [1]', 'Reg! a b|c', 'Bar!|let g:log += [1]',
  '1,2call G()|3G|let g:log += [1]', '1|2|3|let g:log += [line(".")]', '|let g:log += [1]', '||let g:log += [1]', '3|', ':::let g:log += [1]|:2|:let g:log += [line(".")]',
  '*|let g:log += [1]', "'<,'>d|let g:log += [1]", '#!nope|let g:log += [1]', '"nope|let g:log += [1]', 'let g:log += [1] | " x|let g:log += [2]',
  'k a|\'a|ka|let g:log += [line("\'a")]', 'mark b|delmarks b|\'b|let g:log += [1]', '1d a|2put a|let g:log += getline(1, "$")', '1d 2|let g:log += [line("$")]', '1d x y|let g:log += [1]',
  '1y =|let g:log += [1]', '1>|1,2>>|let g:log += getline(1, "$")', '1p|1#|1l|1list #|1,2=|=', 'set ts=5 sw=3|let g:log += [&ts, &sw]|set nope|let g:log += [1]', 'set ts=5 " x|set ts?',
  "map <F5> :let g:log += [1]<Bar>let g:log += [2]<CR>|let g:log += [maparg('<F5>')]", 'map <F6> a\\|b|let g:log += [maparg("<F6>")]', 'map <F7> a\22|b|let g:log += [maparg("<F7>")]',
  'autocmd User X let g:log += [1]|let g:log += [2]\ndoautocmd User X|let g:log += [3]', 'augroup zz|autocmd! User X|augroup END|let g:log += [1]',
  'command! -bar Q let g:log += [1]|let g:log += [2]\nQ|let g:log += [3]', 'edit! +2 |let g:log += [line(".")]', 'edit! ++ff=dos +2 |let g:log += [&ff, line(".")]', 'enew! ++nope|let g:log += [1]',
  'enew +let\\ g:log+=[7]\\|let\\ g:log+=[8] x\\|y|let g:log += [expand("%")]', 'enew|file a\\|b|let g:log += [expand("%")]|file %:t\\|c|let g:log += [expand("%"), 1]',
  "sort|1move $|copy 0|join|let g:log += getline(1, '$')", 'delete _ 2|undo|redo|let g:log += getline(1, "$")', 'lua G1 = "|"\nlet g:log += [luaeval("G1")]', 'global|let g:log += [1]',
  'let g:a =<< trim E\n  x|y\n  E\nlet g:log += g:a', 'append|let g:log += [1]\nx|y\n.\nlet g:log += getline(1, "$")', 'return 1|let g:log += [1]', 'finish|let g:log += [1]',
  "function! H()\nlet g:log += [1]|let g:log += [2]|return 5|let g:log += [6]\nendfunction\nlet g:log += [H()]|let g:log += [7]",
  'function! H()\nreturn 1\nendfunction|let g:log += [H()]|let g:log += [2]', 'function! H()\nendfunction |', 'let g:log += [1]|function! H()\nreturn 3\nendfunc | " x',
  'execute "function! H()\\nreturn 4\\nendfunction|let g:log += [H()]"|let g:log += [2]', 'function! H()\nfunction! g:I()\nreturn 5\nendfunction|let g:log += [6]\nendfunction|call H()|let g:log += [g:I()]',
  'redir => g:r|echo "in"|redir END|let g:log += [g:r]', 'eval g:log->add("e|f")|let g:log += [1]', 'nope|let g:log += [1]', 'Nope x|let g:log += [1]', "wincmd s|close|let g:log += [winnr('$')]", "exe 'normal' \"ix|y\\e\"|let g:log += getline(1, 1)",
}
local function each(kind, run, text)
  cmd 'silent! %bwipeout!'
  vim.o.tabstop, vim.o.shiftwidth, vim.o.verbose = 8, 8, 0
  api.nvim_buf_set_lines(0, 0, -1, true, { 'a one', 'b two a', 'c a', 'd four' })
  cmd '1'
  vim.g.log, vim.g.n = {}, 0
  cmd 'messages clear'
  local ok, err = pcall(run, text)
  out.text[#out.text + 1] = { kind .. text, ok, tostring(err), vim.inspect(vim.g.log), fn.execute 'messages', api.nvim_buf_get_lines(0, 0, -1, true) }
end
for _, line in ipairs(lines) do
  each('exec2: ', function(text) return vim.inspect(api.nvim_exec2(text, { output = true })) end, line)
  each('silent!: ', function(text) return fn.execute(text, 'silent!') end, line)
  if not line:find '\n' then
    each('feedkeys: ', function(text) api.nvim_feedkeys(':' .. text:gsub('\22', '\22\22') .. '\r', 'ntx', false) end, line)
  end
end

local function chain(one) return function(n) return one:rep(n - 1, '|') end end
local many = {
  { 'let', chain 'let g:q = 1', cmd },
  { 'let list', chain 'let [g:q, g:r] = [1, 2]', cmd },
  { 'unlet', chain 'let g:q = 1|unlet g:q', cmd },
  { 'call', chain 'call F(1)', cmd },
  { 'eval', chain 'eval 1', cmd },
  { 'echo', chain 'silent echo 1', cmd },
  { 'if', chain 'if 1|endif', cmd },
  { 'if 0', function(n) return 'if 0|' .. ('let g:q = 1|'):rep(n) .. 'endif' end, cmd },
  { 'set', chain 'set ts=4', cmd },
  { 'substitute', chain 's/z/y/e', cmd },
  { 'user command', chain 'Quiet', cmd },
  { 'range', chain '1', cmd, 4 },
  { 'modifier', function(n) return ('silent '):rep(n) .. 'let g:q = 1' end, cmd },
  { 'execute', chain 'let g:q = 1', function(text) fn.execute('execute ' .. fn.string(text)) end },
  { 'execute each', chain 'execute "let g:q = 1"', cmd },
  { 'nvim_command', chain 'let g:q = 1', api.nvim_command },
  { 'nvim_exec2 lines', function(n) return ('let g:q = 1\n'):rep(n) end, function(text) api.nvim_exec2(text, {}) end },
  { 'global', chain 'let g:q = 1', function(text) cmd('1global/^/' .. text) end },
  { 'autocmd', chain 'let g:q = 1', function(text) cmd('autocmd! User Many ' .. text) cmd 'doautocmd User Many' end },
  { 'command', chain 'let g:q = 1', function(text) cmd('command! Many ' .. text) cmd 'Many' end },
  { 'normal', function(n) return 'normal! ' .. ('x'):rep(n) end, cmd },
  { 'mapping', chain 'let g:q = 1', function(text)
    cmd('nnoremap <F8> :' .. text:gsub('|', '<Bar>') .. '<CR>') api.nvim_feedkeys(vim.keycode '<F8>', 'tx', false) end, 4 },
  { 'source line', chain 'let g:q = 1', function(text) fn.writefile({ text }, vim.env.OUT .. '.vim') cmd('source ' .. vim.env.OUT .. '.vim') end },
  { 'source continuation', function(n) return ('\n\\ |let g:q = 1'):rep(n) end,
    function(text) fn.writefile(vim.split('let g:q = 1' .. text, '\n'), vim.env.OUT .. '.vim') cmd('source ' .. vim.env.OUT .. '.vim') end },
}
cmd 'command! -bar Quiet let g:q = 1'
local count = tonumber(vim.env.COUNT)
for _, case in ipairs(many) do
  local best = {}
  for i, n in ipairs { count, 4 * count } do
    local text = case[2](math.floor(n / (case[4] or 1)))
    for _ = 1, 3 do
      local from = work()
      case[3](text)
      best[i] = math.min(best[i] or math.huge, work() - from)
    end
  end
  out.time[#out.time + 1] = { case[1], best[1], best[2] }
end
io.open(vim.env.OUT, 'w'):write(vim.json.encode(out))
cmd 'qa!'
"""
# A chain of fewer million instructions is too short to see how it grows.
VISIBLE = 4


def run(binary: Path, work: Path, count: int) -> dict:
    out = work / "out"
    out.unlink(missing_ok=True)
    (work / "t.lua").write_text(LUA, encoding="utf-8")
    command = [str(binary), "--clean", "-n", "--headless", "-S", str(work / "t.lua"), "-c", "cquit"]
    done = subprocess.run(
        command,
        env=editor_env(binary, work, OUT=str(out), COUNT=str(count)),
        cwd=work, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=300,
    )
    if done.returncode or not out.exists():
        raise SystemExit(f"FAIL {binary} ended with {done.returncode}: {done.stderr[-1500:]}")
    return json.loads(without_time(out.read_text(encoding="utf-8")))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--times", action="store_true", help="print the million instructions of both editors")
    parser.add_argument("--count", type=int, default=2000)
    args = parser.parse_args()
    binary, oracle = args.binary.resolve(), pinned_nvim()
    with tempfile.TemporaryDirectory(prefix="command-chain-") as name:
        work = Path(name).resolve()
        got = run(binary, work, args.count)
        want = run(oracle, work, args.count)
    failures = [f"text: {g}\n  nvim: {w}" for g, w in zip(got["text"], want["text"], strict=True) if g != w]
    for (label, few, more), (_, nvim_few, nvim_more) in zip(got["time"], want["time"], strict=True):
        if args.times:
            print(f"{label:20} {few:9.1f} {more:9.1f}   nvim {nvim_few:9.1f} {nvim_more:9.1f}")
        growth, allowed = more / max(few, 0.1), max(5.0, 1.2 * nvim_more / max(nvim_few, 0.1))
        if available() and more > VISIBLE and growth > allowed:
            failures.append(f"work: {label}: 4 times the commands took {growth:.1f} times the instructions (at most {allowed:.1f})")
    if failures:
        raise SystemExit("FAIL ex_command_chain_parity\n" + "\n".join(failures[:12]) + f"\n{len(failures)} failures")
    print(f"PASS ex_command_chain_parity ({len(got['text'])} lines, {len(got['time'])} kinds of chains)")


if __name__ == "__main__":
    main()
