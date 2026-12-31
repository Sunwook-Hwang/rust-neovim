#!/usr/bin/env python3
"""The ruler on a closed fold shows the same column as nvim after the number column changes.

In a closed fold the cursor's virtual column is the first one ("2,8-1"), but a redraw that lost the
column settles the real one again when it draws a line ("2,8"). Both states are visible in the ruler
and in every later step that uses the column, so rvim must settle it in the same place as nvim.

For each cursor position on a closed fold: each command that changes the number column, then a move,
with and without a decoration provider; the ruler text must equal the oracle's after every step.

usage: closed_fold_ruler_parity.py [BIN]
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

RESET = r"""
vim.cmd('silent! only!|%bwipe!|set all&')
vim.o.ruler, vim.o.laststatus, vim.o.swapfile, vim.o.showcmd = true, 0, false, false
vim.o.lines, vim.o.columns = 24, 80
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two abcdef ghi', 'three', 'four', 'five \tx y', 'six' })
vim.o.foldmethod = 'manual'
vim.cmd('2,4fold')
local ns = vim.api.nvim_create_namespace('closed_fold_ruler')
vim.api.nvim_set_decoration_provider(ns, ... and { on_win = function() end, on_line = function() end } or {})
"""
RULER = r"""
local r = {}
for i = vim.o.columns - 30, vim.o.columns do r[#r + 1] = vim.fn.screenstring(vim.o.lines, i) end
return vim.trim(table.concat(r))
"""
STARTS = ("2G", "2Gzo7lzc", "3Gzo2lzc")
CHANGES = ("set nu", "set rnu", "set nu rnu", "set stc=%l", "set nu nuw=8", "set nu cuc", "set nu list", "set nowrap nu",
           "set cul nu", "set nu lbr", "set fdc=2", "set cuc")
MOVES = ("", "l", "0", "j", "<C-L>", "<C-W>s")


def rulers(binary: str) -> dict[tuple, list[str]]:
    session = Session(binary, editor_env(binary))
    try:
        session.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "rgb": True}])

        def step(keys: str) -> str:
            session.request("nvim_input", [keys])
            session.request("nvim_eval", ["1"])
            return session.request("nvim_exec_lua", [RULER, []])

        seen = {}
        for provider in (False, True):
            for start in STARTS:
                for change in CHANGES:
                    session.request("nvim_exec_lua", [RESET, [provider]])
                    seen[provider, start, change] = [step("<Esc>" + start), step(f":{change}<CR>"), step("l")]
                for move in MOVES:
                    session.request("nvim_exec_lua", [RESET, [provider]])
                    seen[provider, start, move, "set nu"] = [step("<Esc>" + start), step(move), step(":set nu<CR>")]
        return seen
    finally:
        session.close()


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    got, want = rulers(binary), rulers(str(oracle_path()))
    assert any(text.startswith("2,8-1 ") for texts in want.values() for text in texts), "no closed fold in the ruler"
    wrong = [f"{case}: rvim {got[case]} nvim {want[case]}" for case in want if got[case] != want[case]]
    for line in wrong[:8]:
        print("FAIL", line)
    print(f"closed fold ruler: {len(want)} cases, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
