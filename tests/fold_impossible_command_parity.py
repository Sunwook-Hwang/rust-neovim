#!/usr/bin/env python3
"""Fold commands on folds that line changes left outside the buffer do what they do in nvim 0.12.6.

A filter, :move or :copy can leave a fold that starts before the first line, ends after the last one or ends before
it starts, until 'foldmethod' computes the folds again (`fold_line_change_sequence_parity.py` compares the folds
themselves). Each case runs generated line changes and then one command that uses the folds without looking at them
first: zE zD zd zo zc zO zC za zA zv zx zX zj zk [z ]z zf, :fold*, foldtext(), foldtextresult(),
nvim_win_text_height(), a redraw with 'foldcolumn', scrolling, :mkview and an operator. Recorded are errors, results,
text, cursor, folds and the change events afterwards. nvim itself ends with a signal on some cases: there rvim has to go on.

Usage: [FOLD_COMMANDS=n] fold_impossible_command_parity.py [rvi-binary]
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
from fold_line_change_sequence_parity import CHANGES, LINES, RANGES, ROOT, quoted

METHODS = ["marker", "marker", "marker", "manual", "manual", "indent", "expr", "syntax"]
NORMAL = ["zE", "zD", "zd", "zo", "zc", "zO", "zC", "za", "zA", "zv", "zx", "zX", "zj", "zk", "[z", "]z", "zfj", "zfG", "2zF",
          "zM", "zR", "zn", "zN", "zi", "zm", "zr", "dd", "yyP", ">>", "gqq", "Vjd", "VzD", "VGzd", "ggVGzO", "ggVGzC", "gj",
          "gk", "2j", "2k", "\x05", "\x04", "\x15", "H", "M", "L", "zt", "zb", "zz", "gUU", "J", "p"]
COMMANDS = ["%foldopen", "%foldopen!", "%foldclose", "%foldclose!", "2,3fold", "%fold", "folddoopen s/$/+/", "folddoclosed s/$/-/",
            "setlocal foldcolumn=4 | redraw", "setlocal foldtext=foldtext() | normal! zM\n redraw", "mkview! 1 | loadview 1",
            "%s/$/;/", "2,3m0", "%d", "1,2j", "setlocal foldmethod=manual | normal! zE",
            "setlocal foldmethod=manual | normal! ggVGzD", "setlocal foldmethod=diff"]
RESULTS = ["foldtext()", "map(range(0, line('$') + 2), 'foldtextresult(v:val)')", "map(range(0, line('$') + 2), 'foldlevel(v:val)')",
           "map(range(0, line('$') + 2), '[foldclosed(v:val), foldclosedend(v:val)]')", "nvim_win_text_height(0, {})",
           "nvim_win_text_height(0, {'start_row': 1, 'end_row': 2})", "nvim_win_text_height(0, {'start_row': line('$') - 1})",
           "map(range(1, line('$')), 'nvim_win_text_height(0, {\"start_row\": v:val - 1, \"end_row\": v:val - 1})')",
           "winsaveview()", "[winline(), screenpos(0, line('$'), 1), line('w$')]", "getregion([0, 1, 1, 0], [0, 2, 1, 0], #{type: 'V'})"]
# Finding #654.
FOUND = [("marker", ["\t}}}", "END", "\ty {{{", "x {{{"],
          ["redraw", "2,4t0", "$-1,$t0", "2,4!sed -n 1p", "2,4m3", "3,$d", "2,3<"], use)
         for use in ["normal! " + keys for keys in NORMAL] + COMMANDS + ["=" + result for result in RESULTS]]

PROBE = r"""
local out = assert(io.open(vim.env.PARITY_OUT, 'a'))
vim.o.shell, vim.o.report, vim.o.shortmess = '/bin/sh', 9999, vim.o.shortmess .. 'AI'
vim.o.viewdir = vim.fn.getcwd() .. '/view'
function _G.Level(lnum) return math.min(3, #vim.fn.getline(lnum):match('^\t*')) end
local function folds()
  local r = {}
  for l = 1, vim.fn.line('$') do
    r[l] = ('%d:%d:%d'):format(vim.fn.foldlevel(l), vim.fn.foldclosed(l), vim.fn.foldclosedend(l))
  end
  return table.concat(r, ' ')
end
local function try(f, ...)
  vim.v.errmsg = ''
  local ok, err = pcall(f, ...)
  local text = (ok and '' or tostring(err)) .. '/' .. vim.v.errmsg
  return ' {' .. text:gsub('%s+', ' '):gsub('%S*/probe%.lua', 'PROBE') .. '}'
end
local own = vim.fn.sockconnect('pipe', vim.v.servername, { rpc = true })
local events
local function event(name)
  return function(_, buf, _, ...)
    if buf == vim.api.nvim_get_current_buf() then events[#events + 1] = name .. table.concat({ ... }, ',') end
  end
end
local all = dofile(vim.env.PARITY_CASES)
for i = tonumber(vim.env.PARITY_FIRST), #all do
  local case = all[i]
  vim.cmd('silent! %bwipeout! | enew! | only! | setlocal fdl=0 fdm=manual')
  vim.api.nvim_buf_set_name(0, vim.fn.getcwd() .. '/case' .. i)
  vim.fn.setline(1, case.lines)
  vim.cmd('let &undolevels = &undolevels')
  if case.method == 'expr' then vim.wo.foldexpr = 'v:lua.Level(v:lnum)' end
  if case.method == 'syntax' then vim.cmd('syntax region Block start=/BEGIN/ end=/END/ fold transparent') end
  vim.wo.foldmethod = case.method
  if case.method == 'manual' then vim.cmd('silent! 2,5fold | silent! 3,4fold | silent! 6,7fold') end
  for _, change in ipairs(case.changes) do
    vim.o.undolevels = vim.o.undolevels
    pcall(vim.cmd, 'silent ' .. change)
  end
  events = {}
  vim.api.nvim_buf_attach(0, false, { on_lines = event('lines'), on_bytes = event('bytes') })
  -- A remote client gets the text of the lines.
  if i % 2 == 0 then vim.rpcrequest(own, 'nvim_buf_attach', 0, true, vim.empty_dict()) end
  local r = {}
  if case.use:sub(1, 1) == '=' then
    local value
    r[1] = try(function() value = vim.fn.eval(case.use:sub(2)) end) .. vim.inspect(value)
  else
    r[1] = try(vim.cmd, 'silent ' .. case.use)
  end
  r[2] = vim.inspect({ vim.fn.getline(1, '$'), vim.fn.getpos('.'), vim.fn.mode(1), vim.wo.foldmethod, vim.wo.foldenable })
  r[3] = try(vim.cmd, 'redraw')
  r[4] = folds()
  local screen = {}
  for row = 1, vim.o.lines - 3 do
    for col = 1, 30 do screen[#screen + 1] = vim.fn.screenstring(row, col) end
    screen[#screen + 1] = '$'
  end
  r[5] = table.concat(screen):gsub(' +%$', '$')
  r[6] = try(vim.cmd, 'silent undo') .. vim.inspect(vim.fn.getline(1, '$'))
  r[7] = table.concat(events, ' ')
  vim.cmd('normal! \27')
  out:write((table.concat(r, ' | '):gsub('%s+', ' '):gsub('%z', '^@')), '\n')
  out:flush()
end
out:close()
"""
ENDED = "the editor ended"


def cases(count: int) -> list[tuple[str, list[str], list[str], str]]:
    rng = random.Random(654)
    uses = ["normal! " + keys for keys in NORMAL] + COMMANDS + ["=" + result for result in RESULTS]
    changes = [change for change in CHANGES if not change.startswith(("redraw", "normal! z", "silent! normal!"))]
    table = list(FOUND)
    for i in range(count):
        steps = ["redraw"] + [rng.choice(changes).format(r=rng.choice(RANGES)) for _ in range(rng.randint(2, 6))]
        lines = [rng.choice(LINES) for _ in range(rng.randint(4, 10))]
        table.append((METHODS[i % len(METHODS)], lines, steps, uses[rng.randrange(len(uses))]))
    return table


def run(binary: Path, tmp: Path, table: list[tuple[str, list[str], list[str], str]]) -> list[str]:
    tmp.mkdir(parents=True)
    probe, out, data = tmp / "probe.lua", tmp / "out", tmp / "cases.lua"
    probe.write_text(PROBE, encoding="utf-8")
    data.write_text("return {\n" + "".join(
        f"{{ method = '{m}', lines = {{ {', '.join(map(quoted, ls))} }}, changes = {{ {', '.join(map(quoted, cs))} }}, "
        f"use = {quoted(use).replace(chr(10), chr(92) + 'n')} }},\n"
        for m, ls, cs, use in table) + "}\n", encoding="utf-8")
    lines: list[str] = []
    while len(lines) < len(table):
        out.write_text("", encoding="utf-8")
        ended = subprocess.run(
            [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe), "-c", "qa!"],
            env=editor_env(binary, tmp, PARITY_OUT=str(out), PARITY_CASES=str(data), PARITY_FIRST=str(len(lines) + 1)),
            cwd=tmp, timeout=900, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE, text=True, errors="replace",
        )
        lines += out.read_text(encoding="utf-8", errors="replace").splitlines()
        if len(lines) < len(table):
            lines.append(f"{ENDED}: {ended.returncode} {ended.stderr[-300:]!r}")
    return [line.replace(str(tmp), "TMP") for line in lines]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"fold_impossible_command_parity: missing binary {rvi}")
        return 1
    table = cases(int(os.environ.get("FOLD_COMMANDS", "1500")))
    chunks = [table[i::4] for i in range(4)]
    with tempfile.TemporaryDirectory() as name, ThreadPoolExecutor(4) as pool:
        tmp = Path(name).resolve()
        jobs = [[pool.submit(run, binary, tmp / f"{tag}{i}", chunk) for i, chunk in enumerate(chunks)]
                for binary, tag in ((pinned_nvim(), "nvim"), (rvi, "rvim"))]
        want, got = ([line for job in side for line in job.result()] for side in jobs)
    order = [case for chunk in chunks for case in chunk]
    bad = [(case, w, g) for case, w, g in zip(order, want, got)
           if g.startswith(ENDED) or (w != g and not w.startswith(ENDED))]
    for case, w, g in bad[:int(os.environ.get("FOLD_SHOW", "8"))]:
        print(f"  {case}\n    nvim: {w[:3000]}\n    rvim: {g[:3000]}")
    print(f"fold_impossible_command_parity: {len(table) - len(bad)}/{len(table)} match, ended early: "
          f"nvim {sum(w.startswith(ENDED) for w in want)}, rvim {sum(g.startswith(ENDED) for g in got)}")
    return int(bool(bad))


if __name__ == "__main__":
    sys.exit(main())
