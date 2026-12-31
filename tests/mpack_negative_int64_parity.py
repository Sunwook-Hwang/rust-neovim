#!/usr/bin/env python3
"""vim.mpack round-trips integers below -2^32, as Neovim v0.12.6 does.

Upstream efa6905a20 (#42143): a negative integer whose two's-complement high
word is not 0xffffffff must be written as int64 (0xd3). Before the fix,
-(2^32 + 5) came back as -5. The expected values are 0.12.6's (oracle 0.12.5
has the old encoding); when the pinned `$NVIM_0126` binary is
v0.12.6, its output must match too.

Usage: mpack_negative_int64_parity.py [rvi-binary]
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
VALUES = ["-(2^32 + 5)", "-(3 * 2^32 + 70000)", "-(2^53 - 1)", "-(2^31)", "-(2^31) - 1",
          "-(2^32)", "-(2^32) + 1", "-5", "-129", "-32769", "2^32 + 5", "2^53"]
SCRIPT = "local out = {}\nfor _, v in ipairs({" + ", ".join(VALUES) + """}) do
  out[#out + 1] = ('%.17g %s'):format(v, vim.mpack.encode(v):gsub('.', function(c)
    return ('%02x'):format(c:byte()) end))
  out[#out + 1] = ('%.17g'):format(vim.mpack.decode(vim.mpack.encode(v)))
end
io.write(table.concat(out, '\\n'), '\\n')
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        script = Path(tmp) / "t.lua"
        script.write_text(SCRIPT)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-l", str(script)],
                              env=editor_env(binary), capture_output=True, text=True, timeout=30)
        return proc.stdout.splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "build/reovim/bin/nvim", ROOT / "target/release/rvi"):
        if cand.is_file():
            return cand
    raise SystemExit("mpack_negative_int64_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    got = run(rvi)
    decoded = got[1::2]
    errors = [f"{v}: decoded {d}" for v, d, line in zip(VALUES, decoded, got[0::2])
              if line.split()[0] != d]
    if len(got) != 2 * len(VALUES) or errors:
        print("mpack_negative_int64_parity: FAIL", *(errors or got), sep="\n  ")
        return 1
    oracle = pinned_nvim()
    note = "no v0.12.6 oracle"
    if oracle.is_file():
        want = run(oracle)
        if want != got:
            print("mpack_negative_int64_parity: FAIL: bytes differ from nvim 0.12.6",
                  *(f"{w} | {g}" for w, g in zip(want, got) if w != g), sep="\n  ")
            return 1
        note = "bytes match nvim 0.12.6"
    print(f"mpack_negative_int64_parity: ok ({len(VALUES)} values, {note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
