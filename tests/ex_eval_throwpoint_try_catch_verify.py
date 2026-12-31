#!/usr/bin/env python3
"""Regression tests for try/catch throwpoint formatting when throw_line == 0 (E767)."""
from __future__ import annotations

import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BUILD_DIR = Path(os.environ.get("REOVIM_BUILD_DIR", str(ROOT / "build/reovim")))
NVIM_BIN = BUILD_DIR / "bin/nvim"
RUNTIME_DIR = ROOT / "runtime"


def _run_nvim(args: list[str], cwd: Path) -> subprocess.CompletedProcess[str]:
    env = {
        **os.environ,
        "VIMRUNTIME": str(RUNTIME_DIR),
    }
    return subprocess.run(
        [str(NVIM_BIN), "--clean", "--headless", "-i", "NONE", "-n", *args],
        cwd=cwd,
        env=env,
        capture_output=True,
        text=True,
        timeout=20,
    )


def _assert_no_e767(proc: subprocess.CompletedProcess[str], label: str) -> None:
    combined = proc.stdout + proc.stderr
    assert "E767" not in combined, f"{label}: unexpected E767:\n{combined}"
    assert proc.returncode == 0, f"{label}: rc={proc.returncode}\n{combined}"


def test_minimal_lineless_throw_runs_catch() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-e767-min-") as td:
        tmp = Path(td)
        out_file = tmp / "o"
        proc = _run_nvim(
            [
                f'+try|throw "x"|catch|call writefile(["ok", v:exception, v:throwpoint], "{out_file}")|endtry',
                "+qa!",
            ],
            tmp,
        )
        _assert_no_e767(proc, "minimal lineless throw")
        assert out_file.is_file(), f"catch block did not execute; stderr={proc.stderr!r}"
        lines = out_file.read_text().splitlines()
        assert lines[:2] == ["ok", "x"], lines
        assert len(lines) == 3 and lines[2] and ", line 0" not in lines[2], lines


def test_bufwritepre_caught_error_still_writes_file() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-e767-bwp-") as td:
        tmp = Path(td)
        target = tmp / "f.txt"
        proc = _run_nvim(
            [
                "+au BufWritePre * try|call NoSuch()|catch|endtry",
                f"+e {target}",
                '+call setline(1, "x")',
                "+w",
                "+qa!",
            ],
            tmp,
        )
        _assert_no_e767(proc, "BufWritePre catch")
        assert target.is_file(), f"file was not written; stderr={proc.stderr!r}"
        assert target.read_text() == "x\n", repr(target.read_text())


def test_bufwritepre_undojoin_e790_format_on_save_pattern() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-e767-undojoin-") as td:
        tmp = Path(td)
        target = tmp / "fmt.txt"
        proc = _run_nvim(
            [
                r'+au BufWritePre * try|undojoin|catch /^Vim\%((\a\+)\)\=:E790:/|endtry|call setline(1, "formatted")',
                f"+e {target}",
                '+call setline(1, "raw")',
                "+w",
                "+qa!",
            ],
            tmp,
        )
        _assert_no_e767(proc, "BufWritePre undojoin E790")
        assert target.is_file(), f"file was not written after undojoin catch; stderr={proc.stderr!r}"
        assert target.read_text() == "formatted\n", repr(target.read_text())


def test_script_throw_with_nonzero_line_preserves_line_number() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-e767-script-") as td:
        tmp = Path(td)
        out_file = tmp / "script_out"
        script = tmp / "throw_test.vim"
        script.write_text(
            "try\n"
            '  throw "boom"\n'
            "catch\n"
            f'  call writefile([v:exception, v:throwpoint], "{out_file}")\n'
            "endtry\n"
        )
        proc = _run_nvim([f"+source {script}", "+qa!"], tmp)
        _assert_no_e767(proc, "script throw with line number")
        assert out_file.is_file(), f"script catch did not run; stderr={proc.stderr!r}"
        lines = out_file.read_text().splitlines()
        assert lines[0] == "boom", lines
        assert "throw_test.vim, line 2" in lines[1], lines


def main() -> int:
    if not NVIM_BIN.is_file():
        raise SystemExit(f"Missing nvim binary: {NVIM_BIN}")
    test_minimal_lineless_throw_runs_catch()
    test_bufwritepre_caught_error_still_writes_file()
    test_bufwritepre_undojoin_e790_format_on_save_pattern()
    test_script_throw_with_nonzero_line_preserves_line_number()
    print("ex_eval_throwpoint_try_catch_verify: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
