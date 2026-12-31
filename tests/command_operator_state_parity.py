#!/usr/bin/env python3
"""A Normal-mode command and its operator, compared with Nvim while other code runs in between.

Covers what works on the pending operator from inside the command: text objects, matches that make
it linewise, mouse keys that cancel or move it, page scrolling, an operator that a callback nests
with `:normal`, dot-repeat, counts and registers. `state()` in the callbacks shows the pending operator.
Usage: command_operator_state_parity.py [rvim-binary]
"""
from __future__ import annotations

import os
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env  # noqa: E402
from grid_ascii_runs_regression import Session  # noqa: E402

ORACLE = os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

SETUP = r"""
vim.cmd [[
  set noswapfile mouse=a mousemodel=extend whichwrap& scrolloff=0
  let g:log = []
  onoremap <expr> X Seen('w')
  nnoremap <expr> X Seen('x')
  onoremap Y <Cmd>call Seen('')<CR>
  onoremap Z <Cmd>normal! viw<CR>
  onoremap Q <Cmd>call Nested()<CR>
  func Seen(keys)
    call add(g:log, [state(), mode(1), v:operator, v:register, v:count])
    return a:keys
  endfunc
  func Nested()
    call Seen('')
    normal! 2x
    call Seen('')
    normal! w
  endfunc
  func Op(type)
    call Seen('')
    normal! `[v`]~
    call add(g:log, [a:type, getpos("'["), getpos("']"), state()])
  endfunc
  set operatorfunc=Op
  autocmd TextYankPost * call add(g:log, copy(v:event)) | call Seen('')
  autocmd ModeChanged * call add(g:log, [expand('<amatch>'), state()])
]]
vim.api.nvim_buf_set_lines(0, 0, -1, false, {
  'one two (three four) five', 'if (a) {', '\tcall("x y", [1, 2]);', '}', 'éa 한글 e\204\129x word',
  '<b>tag <i>in</i></b>', 'Sentence one. Sentence two.', '', 'para line', 'last {', 'x', '}',
})
for i = 1, 60 do vim.fn.append('$', 'fill ' .. i) end
vim.g.log = {}
"""

# (cursor, inputs); an input is keys, or a mouse event (button, action, row, column)
CASES: list[tuple[tuple[int, int], list]] = [
    ((1, 4), ["dX"]), ((1, 4), ['"a2dX']), ((1, 4), ["2d3X"]), ((1, 4), ["dY"]), ((1, 4), ["dZ"]),
    ((1, 0), ["dQ"]), ((1, 0), ["dw", "wdQ", "."]), ((1, 4), ["X"]), ((1, 4), ["3X"]),
    ((1, 10), ["dib"]), ((1, 10), ['"qyab']), ((3, 7), ['di"']), ((3, 7), ["da["]), ((6, 9), ["dit"]),
    ((6, 9), ["d2at"]), ((7, 3), ["das"]), ((7, 3), ["d9is"]), ((9, 0), ["dap"]), ((9, 0), ["diw", "j."]),
    ((2, 7), ["d%"]), ((2, 7), ["y%"]), ((3, 1), ["d[{"]), ((3, 1), ["d]}"]), ((3, 1), ["d[m"]),
    ((3, 1), ["d]M"]), ((3, 1), ["2]M"]), ((10, 5), ["d%"]), ((1, 0), ["dfo;;", ",", "d;", "."]),
    ((1, 0), ["dtz"]), ((5, 0), ["df한"]), ((5, 0), ["dt글", "."]), ((5, 0), ["gUiw", "w."]),
    ((1, 0), ["g@w", "."]), ((1, 0), ["2g@@"]), ((1, 0), ["d", ("left", "press", 2, 3)]),
    ((1, 0), ["d", ("right", "press", 2, 3)]), ((1, 0), ["d", ("wheel", "down", 2, 3), "w"]),
    ((1, 0), [("left", "press", 2, 3), ("left", "release", 2, 3), "x"]),
    ((3, 0), ["v", ("left", "press", 5, 3), "d"]), ((3, 0), ["i", ("wheel", "down", 2, 3), "z<Esc>"]),
    ((3, 0), ["d<C-d>"]), ((3, 0), ["d<C-f>"]), ((3, 0), ["2<C-d>", "<C-u>", "x"]), ((30, 0), ["<S-Up>", "x"]),
    ((3, 0), ["dgm"]), ((1, 9), ["dg0"]), ((1, 9), ["dg$"]), ((1, 9), ["dgj"]), ((1, 9), ["d2g_"]),
    ((3, 2), ["d<Esc>", "x"]), ((3, 2), ["dZZ", "x"]), ((3, 2), ["dr", "x"]), ((3, 2), ["d:<Esc>", "x"]),
    ((3, 0), ["d/para<CR>", "."]), ((3, 0), ["d:normal! jj<CR>", "."]), ((3, 0), ["i<C-o>2dX<Esc>"]),
    ((3, 0), ["v2X", "d", "."]), ((3, 0), ["<C-v>j3ld", "."]), ((1, 4), ["dvX"]), ((1, 4), ["dVj", "u", "<C-r>"]),
    ((1, 4), ["viw", "p"]), ((1, 4), ["yiwwviwP", "wviwp"]), ((1, 4), ["cwnew<Esc>", "w.", "u"]),
]

STATE = r"""
local v = vim.fn.winsaveview()
return vim.inspect({ vim.api.nvim_buf_get_lines(0, 0, 14, false), vim.fn.line('$'), v,
  vim.fn.mode(1), vim.g.log, vim.v.errmsg, vim.fn.getreg('"'), vim.fn.getregtype('"'), vim.fn.getreg('a') })
"""


def run(binary: str) -> list[str]:
    seen = []
    with tempfile.TemporaryDirectory() as home:
        for (line, col), inputs in CASES:
            session = Session(binary, editor_env(binary, home))
            try:
                session.request("nvim_ui_attach", [60, 20, {"ext_linegrid": True}], 30)
                session.request("nvim_exec_lua", [SETUP, []], 30)
                session.request("nvim_win_set_cursor", [0, [line, col]], 30)
                for item in inputs:
                    if isinstance(item, str):
                        session.request("nvim_input", [item], 30)
                    else:
                        button, action, row, column = item
                        session.request("nvim_input_mouse", [button, action, "", 0, row, column], 30)
                    # answered while the editor waits for the next key, also with an operator pending
                    seen.append(repr(session.request("nvim_get_mode", [], 30)))
                session.request("nvim_input", ["<C-\\><C-n>"], 30)
                seen.append(session.request("nvim_exec_lua", [STATE, []], 30))
            finally:
                session.close()
    return seen


def main() -> int:
    binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve())
    if not Path(ORACLE).exists():
        print(f"SKIP: no Nvim 0.12.6 at {ORACLE}")
        return 0
    want, got = run(ORACLE), run(binary)
    names = [f"{where} {inputs} #{i}" for where, inputs in CASES for i in [*range(len(inputs)), "end"]]
    bad = [(n, w, g) for n, w, g in zip(names, want, got, strict=True) if w != g]
    for name, w, g in bad[:5]:
        print(f"FAIL {name}\n  nvim: {w}\n  rvim: {g}")
    print(f"command_operator_state_parity: {len(names) - len(bad)}/{len(names)} equal")
    return bool(bad)


if __name__ == "__main__":
    raise SystemExit(main())
