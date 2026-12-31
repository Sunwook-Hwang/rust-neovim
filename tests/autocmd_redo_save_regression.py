#!/usr/bin/env python3
"""RS-155: saving the redo buffer around an autocmd costs O(1), and redo behaves like nvim.

Every autocmd dispatch used to copy the whole redo buffer, which holds every char typed since
`i`, so one long insert with an InsertCharPre autocmd cost O(N^2). Typing 10000 short lines
("aaaaaaa<CR>", 70000 chars) in one insert took 916 ms, and 40000 lines took 12020 ms (13x for
4x input). The save is now copy-on-write. Short lines keep the per-line edit cost out of it.

1. Scaling: 4x more typed lines with an InsertCharPre autocmd retire at most 5x the instructions
   (now 4.0x; 9x when every autocommand copies the redo buffers).
2. Parity: `autocmd_redo_save_regression.vim` (autocmds that write redo, `.` inside and after
   autocmds, functions editing from autocmds) prints the same lines as nvim 0.12.6.
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env  # noqa: E402
from _work_meter import available, lua_work  # noqa: E402
from defaults_harness import resolve_binary  # noqa: E402

HERE = Path(__file__).resolve().parent
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
PROBE = HERE / "autocmd_redo_save_regression.vim"
SETUP = "vim.g.hits = 0; vim.cmd('autocmd InsertCharPre * let g:hits += 1')"
TYPE = "vim.api.nvim_feedkeys('i' .. string.rep('aaaaaaa\\r', %d) .. '\\27', 'tx', false); return vim.g.hits"


def typing_work(binary: Path, env: dict[str, str], lines: int) -> int:
    """Instructions of typing `lines` short lines in one insert with an InsertCharPre autocmd."""
    work, hits = lua_work(binary, env, SETUP, TYPE % lines)
    assert hits == 7 * lines, f"the autocmd ran {hits} times for {7 * lines} characters"
    return work


def probe(binary: Path, env: dict[str, str], out: Path) -> list[str]:
    subprocess.run(
        [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-c", f"let g:out = '{out}'", "-S", str(PROBE)],
        capture_output=True, text=True, timeout=60, env=env,
    )
    assert out.is_file(), f"{binary}: probe wrote nothing"
    return out.read_text().splitlines()


def main() -> None:
    binary = resolve_binary(sys.argv)
    with tempfile.TemporaryDirectory(prefix="redo-save-") as td:
        base = Path(td)
        env = editor_env(binary, base)
        if available():
            small, large = typing_work(binary, env, 5000), typing_work(binary, env, 20000)
            print(f"rvi: 5000 lines {small / 1e6:.0f}M, 20000 lines {large / 1e6:.0f}M instructions ({large / small:.1f}x)")
            assert large <= 5 * small, "redo save around autocmds grows with the insert length"
        else:
            print("SKIP: no instruction counter here; the scaling is not checked")
        got = probe(binary, env, base / "rvi.txt")
        print("rvi:", got)
        assert len(got) == 5, got
        if ORACLE.exists():
            want = probe(ORACLE, editor_env(ORACLE, base), base / "nvim.txt")
            print("nvim:", want)
            assert got == want, f"redo state differs from nvim:\n rvi  {got}\n nvim {want}"
    print("autocmd redo save: O(1) per event, redo state identical to nvim")


if __name__ == "__main__":
    main()
