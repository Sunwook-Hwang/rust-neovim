#!/usr/bin/env python3
"""Parity & regression test for #127: nlua_execute_on_key must invoke vim._on_key
on input keys even when no callback is registered via vim.on_key, matching nvim 0.12.6.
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

-- 1. Wrap vim._on_key with zero vim.on_key callbacks registered
local orig = vim._on_key
local wrap_hits = 0
vim._on_key = function(...)
  wrap_hits = wrap_hits + 1
  return orig(...)
end
api.nvim_feedkeys('abc', 'tx', false)
vim._on_key = orig

-- 2. Register and remove a vim.on_key callback, then wrap vim._on_key again
local cb_hits = 0
local ns = vim.on_key(function()
  cb_hits = cb_hits + 1
end)
api.nvim_feedkeys('de', 'tx', false)
vim.on_key(nil, ns)

local after_remove_hits = 0
vim._on_key = function(...)
  after_remove_hits = after_remove_hits + 1
  return orig(...)
end
api.nvim_feedkeys('fg', 'tx', false)
vim._on_key = orig

local out = {{
  wrap_hits = wrap_hits,
  cb_hits = cb_hits,
  after_remove_hits = after_remove_hits,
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
    with tempfile.TemporaryDirectory(prefix="on-key-wrapper-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        assert got["wrap_hits"] > 0 and got["after_remove_hits"] > 0, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"on_key_wrapper_dispatch parity mismatch:\ngot={got}\nwant={want}"
    print("PASS on_key_wrapper_dispatch_parity (#127 == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
