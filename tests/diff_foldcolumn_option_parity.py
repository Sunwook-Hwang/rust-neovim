#!/usr/bin/env python3
"""Regression parity test for `diffopt=foldcolumn:<N>` and sibling `diffopt` parsing (P0 #12 / R280).

Verifies exact byte-for-byte parity with Neovim for:
- `diffopt=foldcolumn:<N>` across 0..=9, 10, 12, 99, 208, 256, 2147483647, overflow (>INT_MAX),
  negative, empty, and non-digit inputs (preventing `b'0' + n as u8` ASCII/UTF-8/u8-wrap corruption
  and debug_assert panics in `crates/display/src/diff/windows.rs`).
- Sibling `diffopt` numeric/enum sub-options (`context`, `linematch`, `algorithm`, `inline`,
  `horizontal`+`vertical` conflict).

Usage:
  python3 tests/diff_foldcolumn_option_parity.py [path/to/rvi]
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_RVI = ROOT / "target/release/rvi"


def find_nvim() -> str | None:
    pinned = Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"
    if pinned.is_file():
        return str(pinned)
    return oracle_path()


def probe_batch(bin_path: str, is_rvi: bool, diffopts: list[str]) -> list[tuple[bool, bytes]]:
    env = editor_env(bin_path)

    with tempfile.TemporaryDirectory(prefix="diff_fdc_parity_") as td:
        td_path = Path(td)
        out_path = td_path / "out.json"
        lua_path = td_path / "probe.lua"
        lua_path.write_text(
            f"""
local opts = vim.json.decode({json.dumps(json.dumps(diffopts))})
local results = {{}}
for i, opt in ipairs(opts) do
  vim.cmd("enew!")
  vim.o.diffopt = "internal,filler,closeoff"
  local ok = pcall(function() vim.o.diffopt = opt end)
  local hex = ""
  if ok then
    vim.cmd("diffthis")
    local s = vim.wo.foldcolumn
    local bytes = {{}}
    for j = 1, #s do
      bytes[j] = string.format("%02x", string.byte(s, j))
    end
    hex = table.concat(bytes)
    vim.cmd("diffoff")
  end
  results[i] = {{ ok = ok, hex = hex }}
end
local f = assert(io.open({json.dumps(str(out_path))}, "wb"))
f:write(vim.json.encode(results))
f:close()
vim.cmd("qa!")
""",
            encoding="utf-8",
        )
        subprocess.run(
            [bin_path, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-S", str(lua_path), "-c", "qa!"],
            env=env,
            capture_output=True,
            timeout=20,
            check=True,
        )
        data = json.loads(out_path.read_text(encoding="utf-8"))
        return [(bool(r["ok"]), bytes.fromhex(r["hex"])) for r in data]


CASES: list[str] = [
    # foldcolumn single digits (0..9)
    *(f"internal,filler,closeoff,foldcolumn:{n}" for n in range(10)),
    # foldcolumn multi-digit / boundary / wrap / overflow / invalid
    "internal,filler,closeoff,foldcolumn:10",
    "internal,filler,closeoff,foldcolumn:12",
    "internal,filler,closeoff,foldcolumn:99",
    "internal,filler,closeoff,foldcolumn:208",
    "internal,filler,closeoff,foldcolumn:256",
    "internal,filler,closeoff,foldcolumn:999",
    "internal,filler,closeoff,foldcolumn:2147483647",
    "internal,filler,closeoff,foldcolumn:99999999999",
    "internal,filler,closeoff,foldcolumn:-1",
    "internal,filler,closeoff,foldcolumn:",
    "internal,filler,closeoff,foldcolumn:abc",
    # sibling diffopt numeric & enum matrix
    "internal,filler,closeoff,context:0",
    "internal,filler,closeoff,context:10",
    "internal,filler,closeoff,context:99999999999",
    "internal,filler,closeoff,context:-1",
    "internal,filler,closeoff,linematch:0",
    "internal,filler,closeoff,linematch:60",
    "internal,filler,closeoff,linematch:99999999999",
    "internal,filler,closeoff,linematch:-1",
    "internal,filler,closeoff,algorithm:histogram,inline:word,foldcolumn:42",
    "internal,filler,closeoff,horizontal,vertical",
]


def main() -> int:
    rvi_bin = sys.argv[1] if len(sys.argv) > 1 else str(DEFAULT_RVI)
    if not Path(rvi_bin).is_file():
        print(f"FAIL diff_foldcolumn_option_parity: missing rvi binary at {rvi_bin}", file=sys.stderr)
        return 1
    nvim_bin = find_nvim()
    if nvim_bin is None:
        print("FAIL diff_foldcolumn_option_parity: nvim binary not found", file=sys.stderr)
        return 1

    nv = probe_batch(nvim_bin, False, CASES)
    rv = probe_batch(rvi_bin, True, CASES)

    failures = 0
    for opt, n_res, r_res in zip(CASES, nv, rv):
        if n_res != r_res:
            failures += 1
            print(f"FAIL {opt}: nvim={n_res!r} rvi={r_res!r}", file=sys.stderr)

    if failures:
        print(
            f"FAIL diff_foldcolumn_option_parity ({failures}/{len(CASES)} cases mismatched)",
            file=sys.stderr,
        )
        return 1

    print(f"PASS diff_foldcolumn_option_parity ({len(CASES)}/{len(CASES)} cases == nvim)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
