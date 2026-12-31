#!/usr/bin/env python3
"""Regression test for Bug #47: Quickfix empty-stack operations must never SIGSEGV
and must match nvim-0.12.6 exit-code and error-message parity."""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_CAND = ROOT / "build" / "reovim-verify" / "bin" / "nvim"
DEFAULT_BASE = Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"

CASES: list[tuple[str, list[str]]] = [
    ("empty_$cc", ["-u", "NONE", "-c", "$cc", "+qa!"]),
    ("empty_%cc", ["-u", "NONE", "-c", "%cc", "+qa!"]),
    ("empty_cfile_missing", ["-u", "NONE", "-c", "cfile /nonexistent_xyz_999", "+qa!"]),
    ("empty_cgetfile_missing", ["-u", "NONE", "-c", "cgetfile /nonexistent_xyz_999", "+qa!"]),
    ("empty_caddfile_missing", ["-u", "NONE", "-c", "caddfile /nonexistent_xyz_999", "+qa!"]),
    ("empty_cfirst", ["-u", "NONE", "-c", "cfirst", "+qa!"]),
    ("empty_clast", ["-u", "NONE", "-c", "clast", "+qa!"]),
    ("empty_cnext", ["-u", "NONE", "-c", "cnext", "+qa!"]),
    ("empty_cprev", ["-u", "NONE", "-c", "cprev", "+qa!"]),
    ("empty_copen", ["-u", "NONE", "-c", "copen", "+qa!"]),
    ("empty_cwindow", ["-u", "NONE", "-c", "cwindow", "+qa!"]),
    ("empty_cexpr_empty", ["-u", "NONE", "-c", "cexpr []", "-c", "$cc", "+qa!"]),
    ("empty_cbuffer", ["-u", "NONE", "-c", "cbuffer", "-c", "$cc", "+qa!"]),
    ("empty_$ll", ["-u", "NONE", "-c", "$ll", "+qa!"]),
    ("empty_%ll", ["-u", "NONE", "-c", "%ll", "+qa!"]),
    (
        "freed_stack_then_$cc_and_cfile",
        [
            "-u",
            "NONE",
            "-c",
            "call setqflist([], 'f')",
            "-c",
            "$cc",
            "-c",
            "cfile /nonexistent_xyz_999",
            "+qa!",
        ],
    ),
    (
        "empty_getqflist_props",
        [
            "-u",
            "NONE",
            "-c",
            "let d = getqflist({'id': 0, 'idx': 0, 'size': 0, 'nr': 0, 'title': 1}) | if d.size != 0 || d.id != 0 | cquit 2 | endif",
            "+qa!",
        ],
    ),
]


def run_case(bin_path: Path, args: list[str], is_cand: bool) -> tuple[int, str]:
    env = editor_env(bin_path)
    if is_cand:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    proc = subprocess.run(
        [str(bin_path), "--headless", "--clean", "-i", "NONE"] + args,
        capture_output=True,
        text=True,
        timeout=15,
        env=env,
    )
    return proc.returncode, proc.stderr.strip()


def main() -> int:
    cand_arg = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("RVIM_BIN", str(DEFAULT_CAND))
    cand = Path(cand_arg)
    base = Path(os.environ.get("NVIM_BASELINE_BIN", str(DEFAULT_BASE)))
    if not cand.exists():
        print(f"FAIL: candidate binary missing: {cand}", file=sys.stderr)
        return 1
    has_base = base.exists()
    failures: list[str] = []
    for label, args in CASES:
        c_rc, c_err = run_case(cand, args, is_cand=True)
        if c_rc != 0:
            failures.append(f"{label}: cand rc={c_rc} err={c_err!r}")
            continue
        if has_base:
            b_rc, b_err = run_case(base, args, is_cand=False)
            if (c_rc, c_err) != (b_rc, b_err):
                failures.append(
                    f"{label}: parity mismatch cand=({c_rc}, {c_err!r}) vs base=({b_rc}, {b_err!r})"
                )
    if failures:
        print("FAIL quickfix_empty_stack_parity_bug47:")
        for line in failures:
            print(f"  - {line}")
        return 1
    mode = f"vs {base.name}" if has_base else "standalone"
    print(f"PASS quickfix_empty_stack_parity_bug47 ({len(CASES)} cases {mode})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
