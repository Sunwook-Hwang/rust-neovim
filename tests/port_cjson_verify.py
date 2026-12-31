#!/usr/bin/env python3
"""Verify vim.json (lua-cjson port) against the C-captured golden fixture."""

from __future__ import annotations

import difflib
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CORPUS = ROOT / "tests" / "fixtures" / "vendored" / "cjson" / "corpus.lua"
GOLDEN = ROOT / "tests" / "fixtures" / "vendored" / "cjson" / "golden.txt"


def resolve_bin() -> Path:
    if len(sys.argv) > 1:
        return Path(sys.argv[1])
    for candidate in (
        ROOT / "build" / "reovim" / "bin" / "nvim",
        ROOT / "rvim",
        ROOT / "build" / "stable" / "bin" / "nvim",
    ):
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return candidate
    raise SystemExit("port_cjson_verify: no nvim/rvi binary found")


def main() -> int:
    binary = resolve_bin()
    if not GOLDEN.is_file():
        print(f"port_cjson_verify: missing golden fixture {GOLDEN}", file=sys.stderr)
        return 1

    env = os.environ.copy()
    env.pop("VIMRUNTIME", None)
    proc = subprocess.run(
        [str(binary), "--clean", "--headless", "-l", str(CORPUS)],
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        print(
            f"port_cjson_verify: {binary} exited {proc.returncode}\n"
            f"stderr:\n{proc.stderr}",
            file=sys.stderr,
        )
        return 1

    expected = GOLDEN.read_text(encoding="utf-8")
    actual = proc.stdout
    if actual != expected:
        diff = list(
            difflib.unified_diff(
                expected.splitlines(keepends=True),
                actual.splitlines(keepends=True),
                fromfile=str(GOLDEN),
                tofile=f"{binary} output",
            )
        )
        sys.stderr.writelines(diff[:120])
        if len(diff) > 120:
            print(f"... ({len(diff) - 120} more diff lines)", file=sys.stderr)
        return 1

    line_count = len(actual.splitlines())

    # Additional regression checks (re-entrant encode via __len/__index, uppercase 0X10)
    reentrant_lua = r"""
local r1 = vim.json.encode(setmetatable({}, {
  __len = function()
    assert(vim.json.encode({ 1, 2 }) == '[1,2]')
    return 0
  end,
}))
assert(r1 == '[]', 'expected [] got ' .. tostring(r1))

local t_holes = setmetatable({ [1] = 'a', [3] = 'c' }, {
  __index = function(_, k)
    if k == 2 then
      return vim.json.encode({ ok = true })
    end
  end,
})
local r2 = vim.json.encode(t_holes)
assert(r2 == '["a","{\\"ok\\":true}","c"]', 'unexpected r2: ' .. tostring(r2))

local ok_hex, err_hex = pcall(vim.json.decode, '0X10')
assert(not ok_hex, 'expected 0X10 decode error')
assert(
  tostring(err_hex):find('Expected the end but found invalid token at character 2', 1, true),
  'unexpected 0X10 error: ' .. tostring(err_hex)
)
"""
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False, encoding="utf-8") as tf:
        tf.write(reentrant_lua)
        reg_path = Path(tf.name)
    try:
        reg = subprocess.run(
            [str(binary), "--clean", "--headless", "-l", str(reg_path)],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
    finally:
        reg_path.unlink(missing_ok=True)
    if reg.returncode != 0:
        print(
            f"port_cjson_verify: regression checks failed (exit {reg.returncode})\n"
            f"stderr:\n{reg.stderr}",
            file=sys.stderr,
        )
        return 1

    print(f"port_cjson_verify: OK ({line_count} golden vectors + re-entrancy/0X10 regressions matched against {binary})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
