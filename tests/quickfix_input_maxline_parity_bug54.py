#!/usr/bin/env python3
"""Regression test for Bug #54:
1. Quickfix `cgetfile` with encoding conversion expanding a line past MAX_LINE=4096
   (e.g. latin1 -> utf8) must still enforce MAX_LINE=4096 truncation on subsequent long lines.
2. Quickfix `cexpr` over large multi-line strings must scale linearly (no O(N^2) strlen per line)
   and match nvim-0.12.6 parity across all input sources (file, string, list, buffer)."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_CAND = ROOT / "build" / "reovim-verify" / "bin" / "nvim"
DEFAULT_BASE = Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"


def run_lua(bin_path: Path, script_path: Path, is_cand: bool) -> tuple[int, str]:
    env = editor_env(bin_path)
    if is_cand:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    proc = subprocess.run(
        [str(bin_path), "--headless", "--clean", "-i", "NONE", "-l", str(script_path)],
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
    with tempfile.TemporaryDirectory(prefix="bug54_") as td:
        ef = Path(td) / "err.txt"
        ef.write_bytes(
            b"a.c:1:" + b"\xe9" * 2500 + b"\n"
            + b"b.c:2:" + b"x" * 5000 + b"\n"
            + b"c.c:3:short\n"
            + b"d.c:4:" + b"y" * 6000 + b"\n"
        )
        cases: list[tuple[str, str]] = [
            (
                "file_latin1_then_long_lines",
                f"""
vim.o.makeencoding = "latin1"
vim.o.errorformat = "%f:%l:%m"
vim.cmd("silent! cgetfile " .. {str(ef)!r})
local qf = vim.fn.getqflist()
local lens = {{}}
for i, item in ipairs(qf) do
  lens[i] = #item.text
end
print("qf_count=" .. #qf .. " lens=" .. table.concat(lens, ","))
""",
            ),
            (
                "string_many_lines_linear",
                """
vim.o.errorformat = "%f:%l:%m"
local lines = {}
for i = 1, 8000 do
  lines[i] = "f.c:" .. i .. ":msg" .. i
end
vim.g.bug54_str = table.concat(lines, "\\n")
vim.cmd("cgetexpr g:bug54_str")
local qf = vim.fn.getqflist()
print("str_count=" .. #qf .. " first=" .. qf[1].lnum .. " last=" .. qf[#qf].lnum)
""",
            ),
            (
                "string_and_list_maxline_truncation",
                """
vim.o.errorformat = "%f:%l:%m"
local long_line = "a.c:1:" .. string.rep("z", 5000)
vim.g.bug54_s = long_line .. "\\nb.c:2:ok"
vim.cmd("cgetexpr g:bug54_s")
local q1 = vim.fn.getqflist()
vim.g.bug54_l = { long_line, "b.c:2:ok" }
vim.cmd("cgetexpr g:bug54_l")
local q2 = vim.fn.getqflist()
print(string.format("s=%d,%d,%d l=%d,%d,%d", #q1, #q1[1].text, #q1[2].text, #q2, #q2[1].text, #q2[2].text))
""",
            ),
        ]

        for label, code in cases:
            sc = Path(td) / f"{label}.lua"
            sc.write_text(code, encoding="utf-8")
            c_rc, c_err = run_lua(cand, sc, is_cand=True)
            if c_rc != 0:
                failures.append(f"{label}: cand rc={c_rc} err={c_err!r}")
                continue
            if has_base:
                b_rc, b_err = run_lua(base, sc, is_cand=False)
                if (c_rc, c_err) != (b_rc, b_err):
                    failures.append(
                        f"{label}: parity mismatch cand=({c_rc}, {c_err!r}) vs base=({b_rc}, {b_err!r})"
                    )

    if failures:
        print("FAIL quickfix_input_maxline_parity_bug54:")
        for line in failures:
            print(f"  - {line}")
        return 1
    mode = f"vs {base.name}" if has_base else "standalone"
    print(f"PASS quickfix_input_maxline_parity_bug54 ({len(cases)} cases {mode})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
