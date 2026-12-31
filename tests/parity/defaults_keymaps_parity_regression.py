#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""The `_defaults` delegate keymaps, rvim vs official Neovim.

Drives the real keys with `:normal` (empty init.lua, so `vim._comment`, `vim.diagnostic`,
`vim.treesitter._select` and `vim.snippet` back them): `gcc`, `gc{motion}`, dot-repeat, `ygc`,
`dgc`, Visual `gc`, `]d [d ]D [D` with counts, `an in ]n [n ]N [N` and operator-pending
`an`/`in` on a Lua buffer, and snippet / plain `<Tab>`.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import binaries, isolated_env, report  # noqa: E402

SETUP = ("lua vim.diagnostic.set(vim.api.nvim_create_namespace('t'), 0, "
         "{{lnum = 2, col = 2, message = 'a'}, {lnum = 4, col = 0, message = 'b'}, {lnum = 6, col = 1, message = 'c'}})")
# Expands `foo(${1:a}, ${2:b})` in Insert mode, so <Tab> (s-mode mapping) jumps to `b`.
SNIPPET = r"\<Cmd>lua vim.snippet.expand('foo(${1:a}, ${2:b})')\<CR>"

PROBE = r"""
let s:out = {}
set nomore

" Commenting.
enew!
call setline(1, ['local a = 1', '  if x then', '', '    y()', '  end', 'z()'])
setlocal commentstring=--\ %s
normal 1Ggcc
let s:out.gcc = getline(1, '$')
normal 2Ggc3j
let s:out.gc_motion = getline(1, '$')
normal! 6G
normal .
let s:out.dot = getline(1, '$')
normal 2Gygc
let s:out.ygc = [getreg('"'), getregtype('"'), getline(1, '$')]
normal 3Gdgc
let s:out.dgc = getline(1, '$')
normal Vgc
let s:out.visual = getline(1, '$')

" Diagnostics.
enew!
call setline(1, map(range(8), '"line " . v:val'))
{setup}
normal! 1G0
let s:out.diag = []
for keys in [']d', ']d', '2]d', '[d', ']D', '[D', 'gg2]d', 'G3[d']
  execute 'normal ' . keys
  call add(s:out.diag, [keys, line('.'), col('.')])
endfor

" Incremental selection on a Lua buffer (no ftplugin: noautocmd).
enew!
call setline(1, ['local x = foo(1, bar(2, 3))', 'return x'])
noautocmd setlocal filetype=lua
let s:out.select = []
" Read the live Visual area ('v' and '.'): the '< and '> marks only update when Visual ends.
for keys in ['an', 'anan', 'ananan', 'ananin', 'an]n', 'an]n[n', 'an]N', 'an]N[N', 'in', '2an']
  execute "normal! \<Esc>1G0f2"
  execute 'normal v' . keys
  call add(s:out.select, [keys, mode(), getpos('v')[1:2], getpos('.')[1:2]])
  execute "normal! \<Esc>"
endfor

" Operator-pending an / in.
for keys in ['dan', 'd2an', 'yan', 'yin']
  call setline(1, ['local x = foo(1, bar(2, 3))', 'return x'])
  execute "normal! 1G0f2"
  execute 'normal ' . keys
  call add(s:out.select, [keys, getline(1), getreg('"'), getregtype('"')])
endfor

" Without an active snippet <Tab> inserts a tab.
enew!
call feedkeys("ia\<Tab>b\<Esc>", 'xt')
let s:out.plain_tab = [getline(1), v:errmsg]

" Snippet <Tab> with an active snippet.
enew!
{snippet_setup}
call feedkeys("i{snippet}\<Tab>X\<Esc>", 'xt')
let s:out.snippet = [getline(1), v:errmsg]

call writefile([json_encode(s:out)], '{out}')
qa!
"""


def run_one(binary: Path, root: Path) -> dict:
    root.mkdir()
    init = root / "init.lua"
    init.write_text("-- empty user config\n", encoding="utf-8")
    out = root / "state.json"
    probe = root / "probe.vim"
    probe.write_text(PROBE.replace("{setup}", SETUP).replace("{snippet_setup}", "")
                     .replace("{snippet}", SNIPPET).replace("{out}", str(out)), encoding="utf-8")
    proc = subprocess.run(
        [str(binary), "--headless", "-u", str(init), "-i", "NONE", "-n", "-S", str(probe)],
        cwd=root, env=isolated_env(root / "xdg", {"HOME": str(root), "LC_ALL": "C"}),
        stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60, check=False,
    )
    assert out.is_file(), f"{binary} wrote no state (rc={proc.returncode}):\n{proc.stdout}\n{proc.stderr}"
    return json.loads(out.read_text(encoding="utf-8"))


def check(got: dict) -> list[str]:
    """Fixed expectations that tell working keymaps from no-ops (kept from the Lua baseline)."""
    bad = []
    if got["gcc"][0] != "-- local a = 1":
        bad.append(f"gcc: {got['gcc']}")
    if [d[1] for d in got["diag"]][:2] != [3, 5]:
        bad.append(f"]d: {got['diag']}")
    line, err = got["snippet"]
    if not (line.startswith("foo(a, X") and "\t" not in line and not err):
        bad.append(f"snippet <Tab>: {got['snippet']}")
    diag = {keys: ln for keys, ln, _ in got["diag"]}
    if not (diag["gg2]d"] == 5 and diag["G3[d"] == 3):
        bad.append(f"counted ]d/[d: {got['diag']}")
    if got["ygc"][0].count("\n") < 4:
        bad.append(f"ygc: {got['ygc']}")
    if got["dgc"] != ["z()"]:
        bad.append(f"dgc: {got['dgc']}")
    sel = {e[0]: tuple(sorted((e[2], e[3]))) for e in got["select"] if e[1] == "v"}

    def strictly_inside(inner: str, outer: str) -> bool:
        if inner not in sel or outer not in sel:
            return False
        (a, b), (c, d) = sel[inner], sel[outer]
        return c <= a and b <= d and (a, b) != (c, d)

    if not (strictly_inside("an", "anan") and strictly_inside("anan", "ananan")
            and strictly_inside("ananin", "anan")):
        bad.append(f"an/in growth: {got['select']}")
    if got["plain_tab"] != ["a\tb", ""]:
        bad.append(f"plain <Tab>: {got['plain_tab']}")
    return [f"rvim {b}" for b in bad]


def main() -> int:
    name = Path(__file__).stem
    rvim, nvim = binaries(name)
    with tempfile.TemporaryDirectory(prefix="defaults-keymaps-") as td:
        base = Path(td).resolve()
        got = run_one(rvim, base / "rvim")
        ref = run_one(nvim, base / "nvim")
    return report(name, got, ref, extra_failures=check(got))


if __name__ == "__main__":
    raise SystemExit(main())
