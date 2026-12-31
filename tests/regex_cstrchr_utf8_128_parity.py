#!/usr/bin/env python3
r"""Regression parity test for cstrchr_known_len U+0080 / ASCII < 128 boundary (P0 #16).

Verifies exact parity with Neovim 0.12.6 across the full matrix of:
- `regexpengine = 0, 1, 2`
- `ignorecase = false, true`
- Boundary codepoints `U+007F`, `U+0080`, `U+0081`, and raw byte `0x80`
- Multibyte UTF-8 characters with `0x80` continuation bytes (`À` = C3 80, `가` = EA B0 80,
  `一` = E4 B8 80) and POSIX character classes (`[[:upper:]]`, `[[:ident:]]`,
  `[[:keyword:]]`, `[[:print:]]`), plus positive matches on `[\u{007f}]`, `[\u{0080}]`,
  `[\u{0081}]`, and `\\c\u{0080}`.

Usage:
  python3 tests/regex_cstrchr_utf8_128_parity.py [path/to/rvi]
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


LUA_PROBE = r"""
local results = {}
local cases = {
  { "u007f_in_Agrave", "\u{007f}", "[À]" },
  { "u007f_in_self", "\u{007f}", "[\u{007f}]" },
  { "u0080_in_Agrave", "\u{0080}", "[À]" },
  { "u0080_in_ga", "\u{0080}", "[가]" },
  { "u0080_in_cjk_yi", "\u{0080}", "[一]" },
  { "u0080_in_upper", "\u{0080}", "[[:upper:]]" },
  { "u0080_in_ident", "\u{0080}", "[[:ident:]]" },
  { "u0080_in_keyword", "\u{0080}", "[[:keyword:]]" },
  { "u0080_in_print", "\u{0080}", "[[:print:]]" },
  { "u0080_in_self", "\u{0080}", "[\u{0080}]" },
  { "u0081_in_Agrave", "\u{0081}", "[À]" },
  { "u0081_in_self", "\u{0081}", "[\u{0081}]" },
  { "raw80_in_Agrave", "\x80", "[À]" },
  { "raw80_in_upper", "\x80", "[[:upper:]]" },
  { "u0080_search_ga", "가", "\\c\u{0080}" },
  { "u0080_search_Agrave", "À", "\\c\u{0080}" },
  { "u0080_search_self", "\u{0080}", "\\c\u{0080}" },
}

for _, re_engine in ipairs({ 0, 1, 2 }) do
  for _, ic in ipairs({ false, true }) do
    vim.o.regexpengine = re_engine
    vim.o.ignorecase = ic
    for _, c in ipairs(cases) do
      local key = string.format("re%d_ic%d_%s", re_engine, ic and 1 or 0, c[1])
      results[#results + 1] = {
        key = key,
        pos = vim.fn.match(c[2], c[3]),
      }
    end
  end
end

local f = assert(io.open(vim.env.RVIM_CSTRCHR_OUT, "wb"))
f:write(vim.json.encode(results))
f:close()
vim.cmd("qa!")
"""


def probe(bin_path: str, is_rvi: bool) -> list[dict]:
    env = editor_env(bin_path)
    with tempfile.TemporaryDirectory(prefix="cstrchr_128_parity_") as td:
        td_path = Path(td)
        out_path = td_path / "out.json"
        lua_path = td_path / "probe.lua"
        lua_path.write_text(LUA_PROBE, encoding="utf-8")
        env["RVIM_CSTRCHR_OUT"] = str(out_path)
        proc = subprocess.run(
            [bin_path, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-S", str(lua_path), "-c", "qa!"],
            env=env,
            capture_output=True,
            text=True,
            timeout=20,
        )
        if proc.returncode != 0 or not out_path.is_file():
            raise RuntimeError(
                f"{bin_path} failed (rc={proc.returncode}): stdout={proc.stdout!r} stderr={proc.stderr!r}"
            )
        return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> int:
    rvi_bin = sys.argv[1] if len(sys.argv) > 1 else str(DEFAULT_RVI)
    if not Path(rvi_bin).is_file():
        print(f"FAIL regex_cstrchr_utf8_128_parity: missing rvi binary at {rvi_bin}", file=sys.stderr)
        return 1
    nvim_bin = find_nvim()
    if nvim_bin is None:
        print("FAIL regex_cstrchr_utf8_128_parity: nvim binary not found", file=sys.stderr)
        return 1

    nvim_res = probe(nvim_bin, is_rvi=False)
    rvi_res = probe(rvi_bin, is_rvi=True)

    mismatches = [(n, r) for n, r in zip(nvim_res, rvi_res) if n != r]
    if mismatches:
        print(
            f"FAIL regex_cstrchr_utf8_128_parity: {len(mismatches)}/{len(nvim_res)} mismatches:",
            file=sys.stderr,
        )
        for n, r in mismatches[:20]:
            print(f"  {n['key']}: nvim={n['pos']} vs rvi={r['pos']}", file=sys.stderr)
        return 1

    print(f"PASS regex_cstrchr_utf8_128_parity ({len(nvim_res)}/{len(nvim_res)} cases matched Neovim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
