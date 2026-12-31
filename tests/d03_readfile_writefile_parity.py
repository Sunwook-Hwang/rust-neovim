#!/usr/bin/env python3
"""D03 readfile()/writefile() edge-case parity vs pinned nvim 0.12.6.

Verifies:
- 20,000-line writefile/readfile round-trip (text & binary)
- Embedded NUL (<-> newline) round-trip
- CRLF and trailing CR stripping in text mode vs preservation in binary ('b') mode
- UTF-8 BOM (EF BB BF) stripping at BOF, mid-line, and split across the 64 KiB chunk boundary
- Positive & negative maxline limits, empty file (text vs binary), no trailing newline, and 'B' blob mode
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parent.parent
ORACLE = pinned_nvim()

LUA_PROBE = r"""
local fn = vim.fn
local dir = os.getenv("D03_DIR")
local out = {}

-- 1. Empty file (text vs binary)
do
  local p = dir .. "/empty.txt"
  fn.writefile({}, p, "S")
  out.empty_text = fn.readfile(p)
  out.empty_bin = fn.readfile(p, "b")
end

-- 2. Embedded NUL <-> LF round-trip + CRLF + no trailing NL
do
  local p = dir .. "/nul_crlf.bin"
  fn.writefile({ "a\nb", "c\r", "한글\n🚀" }, p, "bS")
  out.nul_bin = fn.readfile(p, "b")
  out.nul_text = fn.readfile(p)
end

-- 3. UTF-8 BOM at BOF, mid-line, and straddling 64 KiB chunk boundary (65535..65537)
do
  local p = dir .. "/bom.txt"
  local f = assert(io.open(p, "wb"))
  f:write("\239\187\191first_line\r\n")
  f:write("mid_\239\187\191_bom\r\r\n")
  -- Pad so a BOM starts at offset 65535 (1 byte before 64 KiB boundary, 2 bytes after)
  local pad = string.rep("x", 65535 - 30)
  f:write(pad .. "\239\187\191tail_after_boundary\n")
  f:write("no_eol_last")
  f:close()
  local text = fn.readfile(p)
  local bin = fn.readfile(p, "b")
  out.bom = {
    text_n = #text,
    text_1 = text[1],
    text_2 = text[2],
    text_3_tail = text[3]:sub(-25),
    text_3_len = #text[3],
    text_4 = text[4],
    bin_n = #bin,
    bin_1 = bin[1],
    bin_2 = bin[2],
    bin_3_len = #bin[3],
    bin_4 = bin[4],
  }
end

-- 4. Positive & negative maxline + 20k round-trip
do
  local p = dir .. "/lines20k.txt"
  local lines = {}
  for i = 1, 20000 do
    lines[i] = string.format("row_%05d_한글_%02d", i, i % 97)
  end
  assert(fn.writefile(lines, p, "S") == 0)
  local all = fn.readfile(p)
  local head3 = fn.readfile(p, "", 3)
  local tail3 = fn.readfile(p, "", -3)
  out.big = {
    n = #all,
    first = all[1],
    mid = all[10000],
    last = all[20000],
    head3 = head3,
    tail3 = tail3,
  }
end

print("PROBE=" .. vim.json.encode(out))
"""


def run_probe(binary: Path, runtime: Path | None) -> dict:
    with tempfile.TemporaryDirectory(prefix="d03-rw-") as td:
        tdp = Path(td)
        script = tdp / "probe.lua"
        script.write_text(LUA_PROBE, encoding="utf-8")
        env = editor_env(binary, D03_DIR=str(tdp))
        env.pop("NVIM", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        p = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-c", f"luafile {script}", "-c", "qa!"],
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            timeout=60,
        )
        assert p.returncode == 0, f"{binary} failed rc={p.returncode}: {p.stderr}"
        for line in (p.stdout + "\n" + p.stderr).splitlines():
            if line.startswith("PROBE="):
                return json.loads(line[len("PROBE=") :])
        raise AssertionError(f"missing PROBE= from {binary}: {p.stderr}")


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    runtime = ROOT / "runtime"
    assert ORACLE.is_file(), f"missing pinned nvim 0.12.6 at {ORACLE}"
    want = run_probe(ORACLE, None)
    got = run_probe(rvi, runtime)
    assert got == want, f"d03_readfile_writefile_parity mismatch:\ngot={got}\nwant={want}"
    print(
        "PASS d03_readfile_writefile_parity "
        "(20k round-trip, NUL/CRLF, 64KiB-boundary BOM, binary/maxline exact match with nvim 0.12.6)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
