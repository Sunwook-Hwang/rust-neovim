#!/usr/bin/env python3
"""Undo and redo at the end of a folded buffer behave as in nvim (#215).

Undo deletes the lines of a change and adds the old ones. A cursor that is behind the end in between
moves to the start of the closed fold there, which evaluates 'foldexpr' on that shorter buffer: what
the expression sees, what it changes (registers, variables) and the cursor must equal the oracle's.

usage: undo_fold_between_lines_parity.py [BIN]
"""
# mode: engine-independent core path; bare --clean (default startup mode) as users run it
from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env, oracle_path  # noqa: E402
from defaults_harness import resolve_binary  # noqa: E402
from grid_ascii_runs_regression import Session  # noqa: E402

FOLDEXPR = r"""
func! Fe()
  call add(g:seen, [v:lnum, line('$'), line('.')])
  if g:side != ''
    let [side, g:side] = [g:side, '']
    try
      exe side
    catch
      call add(g:seen, v:exception)
    endtry
  endif
  return g:level
endfunc"""
CASE = r"""
local change, side, level, method, step = ...
vim.cmd('silent! only!|set all&') vim.cmd('enew!') vim.o.swapfile = false
vim.g.seen, vim.g.side, vim.g.level = {}, '', level
vim.fn.setline(1, { 'alpha beta', 'gamma delta', 'eps zeta', 'eta theta', 'last one' })
vim.cmd('let &ul=&ul')
for _, c in ipairs(change) do vim.cmd(c) end
if step == 'redo' then vim.cmd('silent undo') end
for i, name in ipairs({ '"', '-', '0', '1' }) do vim.fn.setreg(name, 'reg' .. i) end
if method == 'expr' then vim.o.foldexpr = 'Fe()' end
vim.o.foldmethod = method
if method == 'manual' then vim.cmd('silent! 1,$-1fold') end
vim.cmd('normal! G$')
vim.g.seen, vim.g.side = {}, side
local ok, err = pcall(vim.cmd, 'silent ' .. step)
local regs = vim.tbl_map(vim.fn.getreg, { '"', '-', '0', '1' })
return vim.json.encode({ vim.g.seen, ok, tostring(err), regs, vim.fn.getcurpos(), vim.fn.getline(1, '$'),
  vim.fn.foldclosed(1), vim.fn.foldclosed('$'), vim.fn.undotree().seq_cur, vim.fn.getpos("'["), vim.fn.getpos("']") })
"""
CHANGES = (["normal! Gx"], ["normal! 1GxGx"], ["silent %s/a/b/"], ["normal! 4Gxjx"], ["normal! Gdd"], ["normal! Gyyp"], ["silent %d"],
           ["call setline(1, ['z','y','x','w','v'])"], ["normal! 2Gx"])
SIDES = ("", "normal! x", "normal! yy", "call setreg('\"', 'side')", "call cursor(1, 1)")


def results(binary: str) -> dict[tuple, str]:
    session = Session(binary, editor_env(binary))
    try:
        session.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "rgb": True}])
        session.request("nvim_exec2", [FOLDEXPR, {}])
        return {
            (*change, side, level, method, step): session.request("nvim_exec_lua", [CASE, [change, side, level, method, step]])
            for change in CHANGES
            for method, level, sides in (("expr", "=", SIDES), ("expr", "1", SIDES), ("manual", "0", ("",)), ("indent", "0", ("",)))
            for side in sides
            for step in ("undo", "redo")
        }
    finally:
        session.close()


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    got, want = results(binary), results(str(oracle_path()))
    wrong = [case for case in want if got[case] != want[case]]
    for case in wrong[:4]:
        print(f"FAIL {case}:\n  rvim {got[case]}\n  nvim {want[case]}")
    print(f"undo between lines: {len(want)} cases, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
