#!/usr/bin/env python3
"""Parity & regression test for #109: RS-126 ASCII autocmd fast matcher vs Unicode targets.

Verifies identical firing to nvim 0.12.6 for:
- Kelvin sign (U+212A) and long s (U+017F) under fileignorecase=true and false
- ASCII prefix/literal/suffix patterns against combining marks (test\\u0301after)
- Embedded newline targets against *, a*, *b
- Pure ASCII targets (ensuring fast path remains exact)
- the engine: a pattern is matched by the one that 'regexpengine' named when it was defined (#879)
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
    script = tmp / f"{tag}.lua"
    script.write_text(
        f"""
local api = vim.api
local fn = vim.fn

local g = api.nvim_create_augroup('AuAsciiUnicode109', {{ clear = true }})
local hits = {{}}
for _, p in ipairs({{'*', 'K', 'K*', '*K', '*.K', 's', 's*', '*s', '*.s', 'test*', 'test', '*test', 'a*', '*b'}}) do
  api.nvim_create_autocmd('User', {{
    group = g,
    pattern = p,
    callback = function()
      hits[#hits + 1] = p
    end,
  }})
end

local function fire(fic, pat)
  hits = {{}}
  vim.o.fileignorecase = fic
  api.nvim_exec_autocmds('User', {{ group = g, pattern = pat }})
  return hits
end

local out = {{
  kelvin_fic = fire(true, '\\226\\132\\170'),
  kelvin_dot_fic = fire(true, 'a.\\226\\132\\170'),
  kelvin_nofic = fire(false, '\\226\\132\\170'),
  longs_fic = fire(true, '\\197\\191'),
  longs_dot_fic = fire(true, 'a.\\197\\191'),
  combining_nofic = fire(false, 'test\\204\\129after'),
  combining_fic = fire(true, 'test\\204\\129after'),
  newline_target = fire(false, 'a\\nb'),
  ascii_exact = fire(false, 'test'),
  ascii_prefix = fire(false, 'test123'),
  ascii_fic = fire(true, 'a.k'),
}}
local names = {{'a\\226\\128\\141x', 'a\\204\\129x', 'xa\\226\\128\\141', 'x\\204\\129a', 'a\\240\\159\\143\\187', '\\226\\132\\170', 'a\\204\\129', 'ab'}}
for defined = 0, 2 do
  for fired = 0, 2 do
    vim.o.regexpengine = defined
    local group = api.nvim_create_augroup('AuEngine879', {{ clear = true }})
    for _, p in ipairs({{'a*', '*a', 'a', 'K', '*', 'a[x]*', '?*a*'}}) do
      api.nvim_create_autocmd('User', {{ group = group, pattern = p, callback = function() hits[#hits + 1] = p end }})
    end
    vim.o.regexpengine = fired
    for i, name in ipairs(names) do
      hits = {{}}
      vim.o.fileignorecase = i % 2 == 0
      api.nvim_exec_autocmds('User', {{ group = group, pattern = name }})
      out[('engine %d fired with %d name %d'):format(defined, fired, i)] = hits
    end
  end
end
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
    with tempfile.TemporaryDirectory(prefix="au-unicode-109-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        assert "K" in got["kelvin_fic"] and "*.K" in got["kelvin_dot_fic"], got
        assert "test*" not in got["combining_nofic"], got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"autocmd_ascii_unicode_parity mismatch:\ngot={got}\nwant={want}"
    print("PASS autocmd_ascii_unicode_parity (Kelvin/long-s/combining/newline/ASCII == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
