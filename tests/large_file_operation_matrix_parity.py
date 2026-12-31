#!/usr/bin/env python3
"""Every edit of a file in the large-file store, with its undo and redo, does what nvim 0.12.6 does
and is no more work (#664).

`u` after `:%join` did not return on a file of 17 MB with four million lines. The store keeps track of
the data blocks nvim would have; the block of the joined line then took two million short lines, and
each of them summed up the sizes of all lines before it. The matrix runs joins, deletes, substitutions,
copies, moves and inserts of one and of many lines at the start, in the middle and at the end, each
with undo, redo, `:earlier` and `:later`, then reads, `:w` and `:e!`. After each step the text, the line
offsets, the marks, the extmarks, the undo numbers, `b:changedtick` and the `on_bytes` events are those
of nvim, and the instructions of the step are bounded by those of nvim.

The store counts the blocks when somebody listens to `on_bytes` or after a million edits, so the matrix
runs with a listener, without one, and for the long steps with more than a million lines.
usage: large_file_operation_matrix_parity.py [binary]; the work part needs an optimized binary.
"""
from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import _work_meter
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
PROBE = Path(__file__).with_suffix(".lua")
THRESHOLD = 100_000
LIMIT = 1.5
# #800: undo and redo of many deletes look a line up once. They need up to 1.22 times nvim; it was 1.54.
TIGHTER = {"global delete": 1.35, "single deletes at the start": 1.35}
# Millions of instructions that a step may cost besides: the allocator gives memory back to the system
# when the clock says so, in any step (up to 20M seen).
SLACK = 25
LONG = ["join all", "delete all", "join and refill"]
# Lines, whether somebody listens to on_bytes, and the edits (all of them if none is named).
RUNS = [(40_000, True, []), (40_000, False, []), (1_060_000, False, LONG)]


def matrix(binary: Path, home: Path, lines: int, listen: bool, names: list[str]) -> list[dict]:
    home.mkdir()
    text, probe, report = home / "text.txt", home / "probe.lua", home / "report.json"
    text.write_bytes(b"".join(b"xx%d\n" % (i % 10) if i % 10 else b"xxx\n" for i in range(lines)))
    probe.write_text(_work_meter.LUA_WORK + PROBE.read_text(encoding="utf-8"), encoding="utf-8")
    config = json.dumps([str(text), str(home / "written.txt"), listen, names])
    command = [str(binary), "--clean", "--headless", "-i", "NONE", "--cmd", f"set directory={home}//"]
    command += ["--cmd", f"let g:matrix_report = '{report}'"]
    command += ["--cmd", f"let g:matrix = json_decode('{config}')", "-c", f"luafile {probe}", "-c", "qall!"]
    env = editor_env(binary, home, RVIM_LARGE_FILE_THRESHOLD=str(THRESHOLD))
    try:
        done = subprocess.run(command, env=env, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=300)
        said = (done.stdout + done.stderr).decode(errors="replace").strip()
    except subprocess.TimeoutExpired:
        said = "stopped after 300 s"
    steps = json.loads(report.read_text(encoding="utf-8")) if report.exists() else []
    if said:
        print(f"{binary.name} after {len(steps)} steps: {said[-2000:]}")
    return steps


def interrupted_undo(binary: Path, home: Path) -> object:
    """CTRL-C typed while `u` puts back half a million lines: the buffer afterwards."""
    from grid_ascii_runs_regression import Session

    home.mkdir()
    text = home / "text.txt"
    text.write_bytes(b"xxx\n" * 500_000)
    session = Session(str(binary), editor_env(binary, home, RVIM_LARGE_FILE_THRESHOLD=str(THRESHOLD)))
    try:
        session.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True}], 60)
        session.request("nvim_command", [f"set noswapfile | edit {text} | %join"], 120)
        session.request("nvim_input", ["u<C-c>"], 60)
        session.request("nvim_input", ["<C-c>"], 60)
        state = """
          local lines = vim.api.nvim_buf_get_lines(0, 0, -1, true)
          return { #lines, vim.fn.sha256(table.concat(lines, '\\n')), vim.fn.line2byte(#lines + 1),
            vim.fn.undotree().seq_cur, vim.b.changedtick, vim.fn.mode(), vim.bo.modified }"""
        after_undo = session.request("nvim_exec_lua", [state, []], 120)
        session.request("nvim_input", ["<C-r><C-c>"], 60)
        return after_undo, session.request("nvim_exec_lua", [state, []], 120)
    finally:
        session.close()


def main() -> int:
    default = ROOT / "build/reovim/bin/nvim"
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else default).resolve()
    failures = []
    measured = _work_meter.available()
    with tempfile.TemporaryDirectory(prefix="large-matrix-") as directory:
        for at, (lines, listen, names) in enumerate(RUNS):
            where = f"{lines} lines, {'a listener' if listen else 'no listener'}"
            home = Path(directory) / str(at)
            wanted, got = [], []
            for editor, steps in ((ORACLE, wanted), (binary, got)):
                # The same path for both, so that messages with file names are the same text.
                steps += matrix(editor, home, lines, listen, names)
                shutil.rmtree(home)
            if not wanted or len(wanted) != len(got):
                failures.append(f"{where}: {len(got)} of {len(wanted)} steps")
            worst = (0.0, "")
            for want, have in zip(wanted, got):
                step = f"{where}: {want['name']}"
                failures += [
                    f"{step}: {key} is {have.get(key)!r}, nvim: {value!r}"
                    for key, value in want.items()
                    if key != "work" and have.get(key) != value
                ]
                worst = max(worst, (have["work"] / max(want["work"], SLACK), want["name"]))
                if os.environ.get("MATRIX_COSTS"):
                    print(f"{have['work'] / max(want['work'], 0.1):7.2f} {have['work']:9.1f}M {want['work']:9.1f}M {step}")
                if measured and have["work"] > TIGHTER.get(want["name"].rsplit(", ", 1)[0], LIMIT) * want["work"] + SLACK:
                    failures.append(f"{step}: {have['work']:.0f}M instructions, nvim: {want['work']:.0f}M")
            print(f"{where}: {len(got)} steps, at most {worst[0]:.2f} times the work of nvim ({worst[1]})")
        states = [interrupted_undo(editor, Path(directory) / f"interrupt{i}") for i, editor in enumerate((ORACLE, binary))]
        if states[0] != states[1]:
            failures.append(f"CTRL-C while undoing: {states[1]}, nvim: {states[0]}")
    if not measured:
        print("SKIP: the work, no per-process instruction count here")
    print("\n".join(failures[:60]) or "PASS")
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
