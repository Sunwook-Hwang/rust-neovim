#!/usr/bin/env python3
"""Cursor position with 'linebreak' and a 'tabstop' wider than the window.

Vim 9.2.1162 (Neovim v0.12.6 8fc148f96c, Test_linebreak_with_large_tabstop):
the wrapped tab width formula in charsize_regular() must add col_adj before
dividing. In a 20-column window with ts=45 lbr, `$` on "foo<Tab>bar" puts the
cursor at winline() 3, wincol() 8. Before the fix wincol() was 3.
The results must match nvim 0.12.6.

Usage: linebreak_large_tabstop_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
20vnew
setlocal ts=45 linebreak wrap
call setline(1, "foo\tbar")
normal! $
redraw!
call writefile(['winline=' .. winline(), 'wincol=' .. wincol()], $PROBE_OUT)
qa!
"""
EXPECTED = ['winline=3', 'wincol=8']


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        probe = tmp_path / "probe.vim"
        probe.write_text(PROBE)
        out = tmp_path / "out"
        env = editor_env(binary, PROBE_OUT=str(out))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe)],
                              env=env, capture_output=True, text=True, timeout=60)
        return out.read_text().splitlines() if out.is_file() else [f"<exit {proc.returncode}> {proc.stderr[-200:]}"]


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("linebreak_large_tabstop_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if got != EXPECTED:
        print(f"linebreak_large_tabstop_parity: FAIL\n  got  {got}\n  want {EXPECTED}")
        return 1
    note = "no v0.12.6 oracle"
    if ORACLE.is_file():
        want = run(ORACLE, None)
        if want != got:
            print(f"linebreak_large_tabstop_parity: FAIL: nvim 0.12.6 {want} vs rvi {got}")
            return 1
        note = "matches nvim 0.12.6"
    print(f"linebreak_large_tabstop_parity: ok ({note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
