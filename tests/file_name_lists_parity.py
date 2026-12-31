"""Every list of file names is the one of nvim 0.12.6: arguments, search, shell, swap files.

The names that wildcards, backticks, the shell, 'findfunc', 'path' and the swap directories give
are one owned list that the commands read. This drives each of those producers through its
commands: `:args` and its family (escapes, backticks, `**`, 'wildignore', 'suffixes'), `:vimgrep`,
`:mkspell`, `:find`, `gf`, 'findfunc', `:recover` and swapfilelist(), Insert mode file and
dictionary completion, and shells that expand, fail or do not exist.

Usage: file_name_lists_parity.py [rvi-binary]
"""

from __future__ import annotations

import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
FILES = """alpha.c alpha.h alpha.o beta.txt Beta2.txt sp_ace.txt com,ma.txt ~tilde br[ack]et qu'ote
ba`tick do$lar .hidden back.bak deep/a/one.txt deep/a/b/two.txt deep/three.txt src/m.c dir_with/in.txt
한글.txt""".split()
PROBE = r"""
local W, out = vim.env.PARITY_DIR, {}
vim.o.shadafile, vim.o.swapfile = 'NONE', false
local function rec(k, v)
  out[#out + 1] = k:gsub('\n', '\\n') .. ' => ' .. vim.inspect(v, { newline = ' ', indent = '' })
end
local function reset()
  vim.cmd('silent! %argdelete')
  vim.cmd('silent! enew! | set wildignore& suffixes& path& suffixesadd& findfunc= dictionary= shell=/bin/sh')
  vim.cmd.cd(W)
end
local function run(cmd, get)
  vim.v.errmsg = ''
  local ok, e = pcall(vim.api.nvim_exec2, cmd, { output = true })
  rec(cmd, { ok, ok and e.output or tostring(e), vim.v.errmsg, get and get() or 0, vim.v.shell_error })
end
local function args() return { vim.fn.argv(-1), vim.fn.argidx() } end
local function place() return { vim.fn.bufname(), vim.fn.line('.') } end

local patterns = { '*', '*.txt', '*.nothere', '**/*.txt', 'deep/**', '`echo alpha.c beta.txt`',
  [[`printf "a\nb c\n"`]], "`=['x','y z']`", "`='one'`", '`false`', '`nosuchcmd_`', 'sp\\ ace.txt',
  'alpha.c beta.txt', '{alpha,beta}.*', '[ab]*.txt', 'br\\[ack]et', "qu\\'ote", 'ba\\`tick', '$W/alpha.*',
  '${W}/{alpha,beta}*', '$NOSUCHVAR/x*', '~nosuchuser/*', './~*', 'no*there', '.h*', '*/', 'alpha.c alpha.c' }
for _, sh in ipairs { '/bin/sh', '/usr/bin/false', '/no/shell' } do
  for _, p in ipairs(patterns) do
    reset()
    vim.o.shell = sh
    run('args ' .. p, args)
    run('argadd ' .. p, args)
    rec('glob ' .. p, vim.fn.glob(p, false, true))
    rec('expand ' .. p, vim.fn.expand(p, false, true))
    rec('getcompletion ' .. p, vim.fn.getcompletion(p, 'file'))
  end
end
for _, p in ipairs(patterns) do
  reset()
  vim.cmd('args alpha.c beta.txt com,ma.txt deep/three.txt')
  run('argdelete ' .. p, args)
  run('0argadd ' .. p, args)
  -- Not its output: `:vimgrep` shows the name of the file it reads once per second.
  local ok, e = pcall(vim.cmd, 'silent! vimgrep /x/j ' .. p)
  rec('vimgrep ' .. p, { ok, tostring(e), vim.tbl_map(function(i) return vim.fn.bufname(i.bufnr) end, vim.fn.getqflist()) })
end
reset()
vim.cmd('edit alpha.c')
run('argadd', args)
run('args ## alpha.h', args)
vim.cmd('set wildignore=*.o,*.txt suffixes=.h')
for _, p in ipairs { '*', 'alpha.*', 'beta.txt', 'beta*' } do run('args ' .. p, args) end

vim.fn.mkdir(W .. '/spell')
vim.fn.writefile({ 'hello', 'world' }, W .. '/xx.dic')
for _, c in ipairs { 'spell/a xx.dic', 'spell/b *.dic', 'spell/c `echo xx.dic`', 'spell/d nofile', 'nodir/a xx.dic' } do
  reset()
  run('silent! mkspell! ' .. c, function() return vim.fn.readdir(W .. '/spell') end)
end

for _, path in ipairs { '.,,', '.,**', 'deep/**1', ',**/b', 'deep;', 'nodir' } do
  for _, x in ipairs { 'one.txt', 'two.txt', 'm.c', 'three', 'nofile', '*.txt' } do
    reset()
    vim.o.path, vim.o.suffixesadd = path, '.txt'
    run('find ' .. x, place)
    run('2find ' .. x, place)
    rec('findfile ' .. path .. ' ' .. x, vim.fn.findfile(x, path, -1))
    rec('complete ' .. path .. ' ' .. x, vim.fn.getcompletion('find ' .. x:sub(1, 2), 'cmdline'))
  end
end
for _, line in ipairs { 'one.txt', '$W/alpha.c', 'nofile' } do
  reset()
  vim.o.path = '.,**'
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { line })
  vim.bo.modified = false
  run('normal! gf', place)
end
_G.FF = function(a) return vim.tbl_filter(function(x) return x:find(a, 1, true) end, { 'alpha.c', 'sp ace', 'x\ny' }) end
for _, f in ipairs { 'v:lua.FF', 'NoSuch', "{a,c->'text'}", '{a,c->[1,2]}' } do
  for _, a in ipairs { 'a', '', 'none' } do
    reset()
    vim.o.findfunc = f
    run('find ' .. a, place)
    rec('complete ' .. f .. ' ' .. a, { pcall(vim.fn.getcompletion, 'find ' .. a, 'cmdline') })
  end
end

vim.fn.writefile({ 'apple', 'apricot', 'banana' }, W .. '/d1.words')
vim.fn.writefile({ 'apex', 'apple' }, W .. '/d2.words')
local function complete(line, keys, set)
  reset()
  vim.o.completeopt = 'menuone,noinsert'
  for k, v in pairs(set) do vim.o[k] = v end
  _G.R = {}
  vim.api.nvim_feedkeys(vim.keycode('cc' .. line .. keys
    .. '<Cmd>lua R = vim.fn.complete_info({ "items" }).items<CR><C-n><C-y><Esc>'), 'xt', false)
  rec(line .. keys .. vim.inspect(set), { R, vim.api.nvim_get_current_line() })
end
for _, set in ipairs { {}, { wildignore = '*.o', suffixes = '.h' }, { completeopt = 'menuone,noinsert,fuzzy' } } do
  for _, line in ipairs { 'a', 'x alpha.', 'deep/', '$W/a', './', '한', 'nofile', 'x=al', 'ba`' } do
    complete(line, '<C-x><C-f>', set)
  end
end
for _, d in ipairs { 'd1.words', 'd1.words,d2.words', '$W/d2.words', 'nofile' } do
  complete('ap', '<C-x><C-k>', { dictionary = d })
  complete('ap', '<C-n>', { complete = '.,k', dictionary = d })
end
complete('ap', '<C-n>', { complete = 'kd*.words' })

vim.fn.mkdir(W .. '/sw')
vim.cmd('silent! %bwipe! | set updatecount=1 swapfile directory=' .. W .. '/sw')
vim.cmd('edit alpha.c')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'changed' })
vim.cmd('silent preserve')
local data = vim.fn.readblob(vim.fn.swapname('%'))
for _, x in ipairs { 'sw/alpha.c.swo', 'sw/alpha.c.swn', 'sw/beta.txt.swp', '.alpha.c.swk', '.beta.txt.swp' } do
  vim.fn.writefile(data, W .. '/' .. x)
end
rec('own', vim.fn.swapfilelist())
for _, d in ipairs { W .. '/sw,.', '.', 'nodir', '.,' .. W .. '/sw' } do
  vim.o.directory = d
  rec('swapfilelist', vim.fn.swapfilelist())
  for _, c in ipairs { 'beta.txt', 'alpha.h', 'sw/alpha.c.swo', 'nofile', 'alpha.c', 'alpha.c' } do
    vim.cmd('silent! %bwipe!')
    vim.api.nvim_feedkeys(vim.keycode('2<CR>'), 't', false)
    run('recover ' .. c, function() return { vim.fn.bufname(), vim.api.nvim_buf_get_lines(0, 0, -1, false) } end)
    while vim.fn.getchar(0) ~= 0 do end
  end
end
vim.fn.writefile(out, vim.env.PARITY_OUT)
vim.cmd('qa!')
"""


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    work = tmp / "work"
    shutil.rmtree(work, ignore_errors=True)
    for name in FILES:
        file = work / name.replace("_", " ")
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text("x\n", encoding="utf-8")
    probe = tmp / "probe.lua"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "--cmd", "filetype off", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out), PARITY_DIR=str(work), W=str(work)),
        cwd=work, timeout=180, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    text = out.read_text(encoding="utf-8") if out.exists() else "<no output>"
    # The process number and the time of a swap file differ from run to run.
    text = re.sub(r"(process ID: |STILL RUNNING: )\d+", r"\1N", text)
    text = re.sub(r"dated: .*?20\d\d", "dated: D", text)
    return text.splitlines()


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d).resolve()
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want) or len(want) < 500:
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g[:600]}\n  nvim: {w[:600]}")
    print(f"file_name_lists_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
