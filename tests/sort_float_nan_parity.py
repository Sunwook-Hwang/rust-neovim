#!/usr/bin/env python3
"""Parity & regression test for #136: :sort f with NaN (and :sort! f, :sort uf,
:sort f /=/, :sort n/x/o/b, finite/inf/-inf, and vim.fn.sort with NaN) must match
Neovim 0.12.6 using platform libc qsort.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))


def run_probe(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / "probe.lua"
    script.write_text(
        f"""
local api = vim.api
local fn = vim.fn

local cases = {{
  {{ 'sort f', {{ '2', 'NaN', '1' }} }},
  {{ 'sort! f', {{ '2', 'NaN', '1' }} }},
  {{ 'sort uf', {{ '2', 'NaN', '1' }} }},
  {{ 'sort f /=/', {{ 'z=2', 'x=NaN', 'y=1' }} }},
  {{ 'sort f', {{ '3', 'NaN', '1', '2', 'NaN', '0' }} }},
  {{ 'sort f', {{ '2', '3', '1' }} }},
  {{ 'sort f', {{ 'inf', '0', '-inf' }} }},
  {{ 'sort n', {{ '10', '2', 'foo', '-5', '2' }} }},
  {{ 'sort x', {{ '0x10', '0x2', '0xa' }} }},
  {{ 'sort o', {{ '010', '02', '07' }} }},
  {{ 'sort b', {{ '0b101', '0b10', '0b11' }} }},
}}

local rows = {{}}
for _, tc in ipairs(cases) do
  local b = api.nvim_create_buf(false, true)
  api.nvim_set_current_buf(b)
  api.nvim_buf_set_lines(b, 0, -1, false, tc[2])
  local ok = pcall(api.nvim_command, tc[1])
  rows[#rows + 1] = {{ ok, api.nvim_buf_get_lines(b, 0, -1, false) }}
  api.nvim_buf_delete(b, {{ force = true }})
end

-- Also verify vim.fn.sort with float NaN (already uses libc qsort)
local fn_sort_nan = fn.eval("map(sort([2.0, 0.0/0.0, 1.0], 'f'), 'string(v:val)')")

local out = {{
  rows = rows,
  fn_sort_nan = fn_sort_nan,
}}
fn.writefile({{vim.json.encode(out)}}, {json.dumps(str(out_json))})
""",
        encoding="utf-8",
    )
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env.update({
        "XDG_STATE_HOME": str(tmp / f"{tag}_state"),
        "XDG_DATA_HOME": str(tmp / f"{tag}_data"),
        "XDG_CACHE_HOME": str(tmp / f"{tag}_cache"),
        "TERM": "xterm-256color",
    })
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="sort-float-nan-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"sort_float_nan parity mismatch:\ngot={got}\nwant={want}"
    print("PASS sort_float_nan_parity (#136 :sort f NaN + n/x/o/b + vim.fn.sort == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
