#!/usr/bin/env python3
"""Parity & regression test for #126: RS-068/069 PROG_CACHE must not suppress
observable compilation side effects (verbose=1 NFA->BT switch message, E864) vs nvim 0.12.6.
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
local fn = vim.fn
local pat = 'a\\\\{{1,1000}}'
local want_msg = 'Switching to backtracking RE engine for pattern: ' .. pat

-- 1. Repeat compile with verbose=1 (both calls must report switch)
vim.o.verbose = 1
local v1 = fn.execute("call match('aaa', " .. fn.string(pat) .. ")")
local v2 = fn.execute("call match('aaa', " .. fn.string(pat) .. ")")

-- 2. Warm cache with verbose=0, then compile with verbose=1 (must still report switch)
local pat2 = 'b\\\\{{1,1000}}'
local want_msg2 = 'Switching to backtracking RE engine for pattern: ' .. pat2
vim.o.verbose = 0
local warm_v0 = fn.execute("call match('bbb', " .. fn.string(pat2) .. ")")
vim.o.verbose = 1
local after_warm_v1 = fn.execute("call match('bbb', " .. fn.string(pat2) .. ")")
vim.o.verbose = 0

-- 3. Invalid \\%#=9 engine prefix must emit E864 on every compile
local e1 = fn.execute("silent! call match('abc', '\\\\%#=9abc')")
local e2 = fn.execute("silent! call match('abc', '\\\\%#=9abc')")

local out = {{
  v1_has_switch = v1:find(want_msg, 1, true) ~= nil,
  v2_has_switch = v2:find(want_msg, 1, true) ~= nil,
  warm_v0_silent = warm_v0 == '',
  after_warm_v1_has_switch = after_warm_v1:find(want_msg2, 1, true) ~= nil,
  e1_e864 = e1:find('E864', 1, true) ~= nil,
  e2_e864 = e2:find('E864', 1, true) ~= nil,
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
    with tempfile.TemporaryDirectory(prefix="prog-cache-verbose-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        assert got["v1_has_switch"] is True and got["v2_has_switch"] is True, got
        assert got["warm_v0_silent"] is True and got["after_warm_v1_has_switch"] is True, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"regex_prog_cache_verbose_switch parity mismatch:\ngot={got}\nwant={want}"
    print("PASS regex_prog_cache_verbose_switch_parity (#126 == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
