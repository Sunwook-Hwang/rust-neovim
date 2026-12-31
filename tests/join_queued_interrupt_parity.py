#!/usr/bin/env python3
"""Parity & regression test for #132: queued Ctrl-C from an on_bytes callback
during :join (and literal :%s) must abort immediately on the next iteration
before modifying subsequent lines, matching Neovim 0.12.6.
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

-- 1. :join queued Ctrl-C from first on_bytes callback (#132)
local b1 = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b1)
local original = {{ 'alpha', 'beta', '한글', 'delta', 'e\\204\\129' }}
api.nvim_buf_set_lines(b1, 0, -1, false, original)
local join_calls = 0
api.nvim_buf_attach(b1, false, {{
  on_bytes = function()
    join_calls = join_calls + 1
    if join_calls == 1 then
      api.nvim_input(string.char(3))
    end
  end,
}})
local join_ok, join_err = pcall(vim.cmd, '1,5join')
local join_lines = api.nvim_buf_get_lines(b1, 0, -1, false)

-- 2. Literal :%s queued Ctrl-C from first on_bytes callback (sweep of substitute_controller.rs)
local b2 = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b2)
api.nvim_buf_set_lines(b2, 0, -1, false, {{ 'hit 1', 'hit 2', 'hit 3', 'hit 4', 'hit 5' }})
local sub_calls = 0
api.nvim_buf_attach(b2, false, {{
  on_bytes = function()
    sub_calls = sub_calls + 1
    if sub_calls == 1 then
      api.nvim_input(string.char(3))
    end
  end,
}})
local sub_ok, sub_err = pcall(vim.cmd, '%s/hit/OUT/g')
local sub_lines = api.nvim_buf_get_lines(b2, 0, -1, false)

local out = {{
  join_ok = join_ok,
  join_err = join_ok and '' or tostring(join_err):gsub('^.-:%d+: ', ''),
  join_calls = join_calls,
  join_lines = join_lines,
  sub_ok = sub_ok,
  sub_err = sub_ok and '' or tostring(sub_err):gsub('^.-:%d+: ', ''),
  sub_calls = sub_calls,
  sub_lines = sub_lines,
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
    with tempfile.TemporaryDirectory(prefix="join-interrupt-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        assert got["join_ok"] is False and got["join_err"] == "Keyboard interrupt", got
        assert got["join_calls"] == 1 and len(got["join_lines"]) == 5, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"join_queued_interrupt parity mismatch:\ngot={got}\nwant={want}"
    print("PASS join_queued_interrupt_parity (#132 :join + literal :%s queued Ctrl-C == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
