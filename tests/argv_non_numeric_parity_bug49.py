#!/usr/bin/env python3
"""Regression test for Bug #49: argv() with non-numeric first argument (List/Dict/Float/Funcref)
must use tv_get_number_chk(args, NULL) -> -1 semantics (returning the full arglist) and match
nvim-0.12.6 parity across edge cases."""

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
    (
        "argv_non_numeric_list_dict_float",
        [
            "-u",
            "NONE",
            "-c",
            "args a b | silent! let g:r1 = argv([]) | silent! let g:r2 = argv({}) | silent! let g:r3 = argv(1.5) | echomsg string([g:r1, g:r2, g:r3])",
            "+qa!",
        ],
    ),
    (
        "argv_numeric_and_string_edge_cases",
        [
            "-u",
            "NONE",
            "-c",
            "args a b | silent! let g:r = [argv(), argv(-1), argv(0), argv(1), argv(2), argv(-2), argv('abc'), argv('1')] | echomsg string(g:r)",
            "+qa!",
        ],
    ),
    (
        "argv_non_numeric_with_winid",
        [
            "-u",
            "NONE",
            "-c",
            "args x y | silent! let g:r1 = argv([], -1) | silent! let g:r2 = argv({}, 999999) | echomsg string([g:r1, g:r2])",
            "+qa!",
        ],
    ),
    (
        "argv_empty_arglist_non_numeric",
        [
            "-u",
            "NONE",
            "-c",
            "silent! let g:r = [argv([]), argv(-1), argv(0), argv()] | echomsg string(g:r)",
            "+qa!",
        ],
    ),
    (
        "settagstack_non_numeric_curidx",
        [
            "-u",
            "NONE",
            "-c",
            "silent! call settagstack(1, {'curidx': []}) | echomsg string(gettagstack(1).curidx)",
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
        print("FAIL argv_non_numeric_parity_bug49:")
        for line in failures:
            print(f"  - {line}")
        return 1
    mode = f"vs {base.name}" if has_base else "standalone"
    print(f"PASS argv_non_numeric_parity_bug49 ({len(CASES)} cases {mode})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
