#!/usr/bin/env python3
"""Commands that list what was defined print what nvim prints, in time linear in the number of items (#553, #554).

`:syntax list` read every pattern for every group. Each command below lists n and 4n items; the
processor time may grow by the factor of the items and a margin, never by its square, so the load
of the machine does not matter.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local cmd, out = vim.cmd, { text = {}, time = {} }
vim.o.more = false
local function cpu()
  local usage = vim.uv.getrusage()
  return (usage.utime.sec + usage.stime.sec) * 1e6 + usage.utime.usec + usage.stime.usec
end
-- Every kind of syntax item, two regions of one group, links, clusters and :syntax sync.
cmd [[
  syntax clear
  syntax cluster Both contains=ItemA,ItemB
  syntax keyword ItemA alpha beta gam[ma] contained
  syntax keyword ItemA delta nextgroup=ItemB skipwhite skipnl
  syntax case ignore
  syntax keyword ItemB One TWO
  syntax match ItemB /b\+/ contained contains=@Both,ItemC nextgroup=ItemA skipempty
  syntax region ItemC start=/(/ start=/\[/ skip=/\\./ end=/)/ end=/]/ contains=ALLBUT,ItemA keepend
  syntax region ItemC matchgroup=ItemD start=/{/ matchgroup=ItemE end=/}/ oneline fold concealends
  syntax match ItemC "x" conceal cchar=y containedin=ItemB
  syntax match ItemF /f/ transparent
  highlight link ItemA Comment
  highlight default link ItemC ItemA
  syntax sync match SyncA grouphere ItemC /^a/
  syntax sync match SyncB groupthere NONE /^b/
  syntax sync region SyncC start=/1/ end=/2/
  syntax sync minlines=5
]]
-- The two editors have their own runtime directories.
vim.o.helpfile, vim.o.packpath, vim.o.runtimepath = 'help', 'pack', 'runtime'
for _, list in ipairs { 'set all', 'setlocal all', 'setglobal all', 'set! all', 'marks', 'marks aZ', 'registers', 'registers ab"', 'digraphs', 'digraphs!',
  'syntax', 'syntax list', 'syntax list ItemC', 'syntax list ItemA @Both ItemF', 'syntax list Nope',
  'syntax list @Nope', 'syntax sync', 'syntax case', 'syntax list Comment' } do
  local ok, text = pcall(vim.fn.execute, list)
  out.text[#out.text + 1] = { list, text }
end
local many = {
  { 'syntax patterns', 'syntax clear', 'syntax match Q%d /l%dx/', 'syntax list' },
  { 'syntax keywords', 'syntax clear', 'syntax keyword Q%d word%d', 'syntax list' },
  { 'syntax clusters', 'syntax clear', 'syntax cluster C%d contains=Q%d', 'syntax list' },
  { 'syntax sync', 'syntax clear', 'syntax sync match S%d grouphere NONE /l%d/', 'syntax sync' },
  { 'highlight', '', 'highlight Q%d gui=bold guifg=#%06d', 'highlight' },
  { 'map', 'mapclear', 'nnoremap <F2>k%d :echo %d<CR>', 'map' },
  { 'abbreviate', 'abclear', 'abbreviate ab%d value%d', 'abbreviate' },
  { 'command', 'comclear', 'command Cmd%d echo %d', 'command' },
  { 'autocmd', 'autocmd! User', 'autocmd User Ev%d echo %d', 'autocmd User' },
  { 'let', '', 'let g:v%d = %d', 'let g:' },
  { 'function', '', "execute \"function! F%d()\\nreturn %d\\nendfunction\"", 'function' },
  { 'messages', 'messages clear', 'echomsg "m%d %d"', 'messages' },
  { 'menu', 'silent! aunmenu Test', 'menu Test.item%d :echo %d<CR>', 'menu Test' },
  { 'digraphs', '', 'call digraph_set(nr2char(0x4e00 + %d / 90) .. nr2char(0x4e00 + %d %% 90), "A")', 'digraphs' },
  { 'scriptnames', '', 'call writefile([], $OUT .. "%d.vim") | execute "source" $OUT .. "%d.vim"', 'scriptnames' },
  { 'registers', 'let @a = ""', 'let @A = "l%d %d\n"', 'registers' },
  { 'marks', '%delete _', 'call setline(%d, "line %d")', 'marks' },
  { 'set all', 'set path=', 'let &path ..= ",d%d%d"', 'set all' },
}
for _, case in ipairs(many) do
  local best = {}
  for i, count in ipairs { 1000, 4000 } do
    cmd(case[2])
    local lines = {}
    for n = 1, count do lines[n] = case[3]:format(n, n) end
    vim.fn.execute(lines)
    for _ = 1, 3 do
      local from = cpu()
      vim.fn.execute(case[4])
      best[i] = math.min(best[i] or math.huge, cpu() - from)
    end
    cmd(case[2])
  end
  out.time[#out.time + 1] = { case[1], best[1], best[2] }
end
io.open(vim.env.OUT, 'w'):write(vim.json.encode(out))
cmd 'qa!'
"""


def run(binary: Path, work: Path) -> dict:
    out = work / "out"
    out.unlink(missing_ok=True)
    (work / "t.lua").write_text(LUA, encoding="utf-8")
    command = [str(binary), "--clean", "-n", "--headless", "-S", str(work / "t.lua"), "-c", "cquit"]
    done = subprocess.run(
        command, env=editor_env(binary, work, OUT=str(out)), stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=300
    )
    if done.returncode or not out.exists():
        raise SystemExit(f"FAIL {binary} ended with {done.returncode}: {done.stderr[-600:]}")
    return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--times", action="store_true", help="print the times of both editors")
    args = parser.parse_args()
    binary, oracle = args.binary.resolve(), pinned_nvim()
    with tempfile.TemporaryDirectory(prefix="list-scaling-") as name:
        work = Path(name).resolve()
        got = run(binary, work)
        failures = []
        if oracle.is_file():
            want = run(oracle, work)
            for (command, text), (_, mine) in zip(want["text"], got["text"], strict=True):
                if text != mine:
                    failures.append(f":{command}\n--- nvim{text}\n--- got{mine}")
            if args.times:
                for (command, *theirs), (_, *mine) in zip(want["time"], got["time"], strict=True):
                    print(f"{command:16} nvim {theirs} us  got {mine} us")
    # Four times the items: a linear command takes 4 times as long, a quadratic one 16 times.
    # nvim's `:syntax list` is quadratic itself, with a small factor.
    for command, small, large in got["time"]:
        if binary != oracle.resolve() and large > 9 * small + 3000:
            failures.append(f":{command} is not linear: 1000 items {small} us, 4000 items {large} us")
    if failures:
        raise SystemExit("FAIL\n" + "\n".join(failures))
    print(f"PASS list_commands_scaling_parity ({len(got['text'])} outputs, {len(got['time'])} commands)")


if __name__ == "__main__":
    main()
