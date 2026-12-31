#!/usr/bin/env python3
"""Folds after sequences of line changes are those of nvim 0.12.6.

Filters, :move, :copy, :delete, :sort, :join, :global, put, undo and nvim_buf_set_lines() shift the folds of a
window past each other before 'foldmethod' computes them again. Generated sequences run in both editors with each
'foldmethod', without looking at the folds in between (that would repair them). Then a case records foldlevel(),
foldclosed() and foldclosedend() of all lines, whether they are possible (no fold outside the buffer), the text,
and what dd, u and cw do on every third line, each after a redraw as for typed keys. Not with 'foldmethod' manual:
there nvim can go on drawing a closed fold that an undo removed, and its dd then deletes lines outside any fold.

Usage: [FOLD_SEQUENCES=n] fold_line_change_sequence_parity.py [rvi-binary]
"""

from __future__ import annotations

import os
import random
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
METHODS = ["indent", "indent", "marker", "expr", "manual", "syntax", "diff"]
LINES = ["a", "b", "e", "\tc", "\tc", "\t\td", "\t\t\tf", "", "x {{{", "\ty {{{", "z }}}", "\t}}}", "BEGIN", "END"]
RANGES = ["%", "1", "$", "1,2", "2,3", "2,4", "3,$", "1,$-1", "$-1,$", "4"]
CHANGES = ["{r}!sort", "{r}!cat", "{r}!sed -n 1p", "{r}!sort -r", "{r}m$", "{r}m0", "{r}m2", "{r}m3", "{r}t$", "{r}t0",
           "{r}d", "{r}sort", "{r}sort!", "{r}join", "g/./m$", "g/./m0", "g/c/t0", "g/b/d", "g/c/m0", "undo", "undo",
           "redo", "normal! Gp", "normal! ggP", "normal! jyyjp", "redraw", "redraw", "normal! zM", "normal! zR",
           "normal! jza", "call append(1, [\"\\tc\", \"e\"])",
           "call nvim_buf_set_lines(0, 1, 3, v:false, [\"\\tc\", \"\\t\\td\", \"b\"])",
           "call nvim_buf_set_lines(0, 0, -1, v:false, reverse(getline(1, \"$\")))", "2,3>", "2,3<", "r !echo e",
           "silent! 1,3fold", "silent! normal! zE"]
# The cases of finding #650.
FOUND = [("indent", ["e", "\tc", "\tc", "b"], changes) for changes in
         (["redraw", "%!sort", "g/./m$"], ["redraw", "%!sort", "1m$", "%!sort"], ["redraw", "%!sort", "1d"],
          ["redraw", "%!sort", "normal! dd"])]

PROBE = r"""
local out = assert(io.open(vim.env.PARITY_OUT, 'w'))
vim.o.shell, vim.o.report, vim.o.shortmess = '/bin/sh', 9999, vim.o.shortmess .. 'AI'
function _G.Level(lnum) return math.min(3, #vim.fn.getline(lnum):match('^\t*')) end
local function folds()
  local last, r = vim.fn.line('$'), {}
  for l = 1, last do
    local from, to = vim.fn.foldclosed(l), vim.fn.foldclosedend(l)
    r[l] = ('%d:%d:%d%s'):format(vim.fn.foldlevel(l), from, to,
      (from == -1 and to == -1 or from >= 1 and from <= l and to >= l and to <= last) and '' or '!')
  end
  return table.concat(r, ' ') .. ' ' .. vim.inspect(vim.fn.getline(1, '$')):gsub('\n', '')
end
local function try(command)
  local ok, err = pcall(vim.cmd, command)
  return ok and '' or ' {' .. tostring(err):gsub('%s+', ' '):gsub('%S*/probe%.lua', 'PROBE') .. '}'
end
for _, case in ipairs(dofile(vim.env.PARITY_CASES)) do
  vim.cmd('silent! %bwipeout! | enew! | only! | setlocal fdl=0 fdm=manual')
  vim.fn.setline(1, case.lines)
  vim.cmd('let &undolevels = &undolevels')
  if case.method == 'expr' then vim.wo.foldexpr = 'v:lua.Level(v:lnum)' end
  if case.method == 'syntax' then vim.cmd('syntax region Block start=/BEGIN/ end=/END/ fold transparent') end
  if case.method == 'diff' then
    vim.cmd('set diffopt=internal,filler,context:1 | diffthis | vnew')
    vim.fn.setline(1, vim.list_slice(case.lines, 2))
    vim.cmd('diffthis | wincmd p')
  else
    vim.wo.foldmethod = case.method
  end
  if case.method == 'manual' then vim.cmd('silent! 2,5fold | silent! 3,4fold | silent! 6,7fold') end
  local errors = ''
  for _, change in ipairs(case.changes) do
    vim.o.undolevels = vim.o.undolevels
    errors = errors .. try('silent ' .. change)
  end
  local r = { errors, folds() }
  for l = 1, case.method == 'manual' and 0 or vim.fn.line('$'), 3 do
    for _, keys in ipairs({ 'dd', 'cwQ' }) do
      vim.fn.cursor(l, 1)
      vim.cmd('redraw')
      r[#r + 1] = keys .. l .. try('silent normal! ' .. keys) .. ' ' .. folds()
      r[#r + 1] = 'u' .. try('silent undo') .. ' ' .. folds()
    end
  end
  out:write((table.concat(r, ' | '):gsub('\n', '\\n')), '\n')
  out:flush()
end
out:close()
"""


def cases(count: int) -> list[tuple[str, list[str], list[str]]]:
    rng = random.Random(650)
    table = list(FOUND)
    for i in range(count):
        changes = ["redraw"] + [rng.choice(CHANGES).format(r=rng.choice(RANGES)) for _ in range(rng.randint(2, 7))]
        table.append((METHODS[i % len(METHODS)], [rng.choice(LINES) for _ in range(rng.randint(4, 12))], changes))
    return table


def quoted(text: str) -> str:
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"').replace("\t", "\\t") + '"'


def run(binary: Path, tmp: Path, table: list[tuple[str, list[str], list[str]]]) -> list[str]:
    tmp.mkdir(parents=True)
    probe, out, data = tmp / "probe.lua", tmp / "out", tmp / "cases.lua"
    probe.write_text(PROBE, encoding="utf-8")
    data.write_text("return {\n" + "".join(
        f"{{ method = '{m}', lines = {{ {', '.join(map(quoted, ls))} }}, changes = {{ {', '.join(map(quoted, cs))} }} }},\n"
        for m, ls, cs in table) + "}\n", encoding="utf-8")
    ended = subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe), "-c", "qa!"],
        env=editor_env(binary, tmp, PARITY_OUT=str(out), PARITY_CASES=str(data)), cwd=tmp, timeout=900, check=False,
        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, errors="replace",
    )
    lines = out.read_text(encoding="utf-8", errors="replace").splitlines() if out.exists() else []
    if len(lines) < len(table):
        lines.append(f"the editor ended: {ended.returncode} {ended.stderr[-300:]!r}")
    return lines + ["not run"] * (len(table) - len(lines))


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"fold_line_change_sequence_parity: missing binary {rvi}")
        return 1
    table = cases(int(os.environ.get("FOLD_SEQUENCES", "700")))
    chunks = [table[i::4] for i in range(4)]
    with tempfile.TemporaryDirectory() as name, ThreadPoolExecutor(4) as pool:
        tmp = Path(name).resolve()
        jobs = [[pool.submit(run, binary, tmp / f"{tag}{i}", chunk) for i, chunk in enumerate(chunks)]
                for binary, tag in ((pinned_nvim(), "nvim"), (rvi, "rvim"))]
        want, got = ([line for job in side for line in job.result()] for side in jobs)
    order = [case for chunk in chunks for case in chunk]
    bad = [(case, w, g) for case, w, g in zip(order, want, got) if w != g or w == "not run"]
    for (method, lines, changes), w, g in bad[:int(os.environ.get("FOLD_SHOW", "8"))]:
        print(f"  {method} {lines} {changes}\n    nvim: {w[:4000]}\n    rvim: {g[:4000]}")
    print(f"fold_line_change_sequence_parity: {len(table) - len(bad)}/{len(table)} match, impossible folds in "
          f"nvim {sum(':0:' in w or '!' in w for w in want)}, rvim {sum(':0:' in g or '!' in g for g in got)}")
    return int(bool(bad))


if __name__ == "__main__":
    sys.exit(main())
