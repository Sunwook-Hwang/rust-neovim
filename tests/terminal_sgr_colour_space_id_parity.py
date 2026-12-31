#!/usr/bin/env python3
""":terminal SGR truecolour with an ITU-T T.416 colour space id (Neovim #41491).

Upstream v0.12.6 4777d27a19: in `38:2::R:G:B` (and `48:2::R:G:B`) the empty
field after `2` is the colour space id. When the colon group holds more than
three values, skip it. Before the fix the id was read as R, so
`38:2::255:128:0` gave rgb(0,255,128) instead of rgb(255,128,0).
Each case prints text with the colon form and the same colour as `38;2;R;G;B`.
The two cells must have the same screen attribute. `38:2:R:G:B` (no id) must
still match, plain text must differ, and `38:2::R:G:B;1` must equal
`38;2;R;G;B;1` (the id is consumed, the `;1` is bold). The results must match nvim 0.12.6.

Usage: terminal_sgr_colour_space_id_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
LUA = r"""
vim.o.termguicolors = true
vim.cmd('terminal cat ' .. _G.arg[1])
vim.wait(10000, function()
  return table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\n'):find('DONE') ~= nil
end)
vim.cmd('redraw')
local out = {}
for row = 1, 2 do
  local a = {}
  for i, col in ipairs({1, 3, 5, 7, 9, 11}) do a[i] = vim.fn.screenattr(row, col) end
  out[#out + 1] = ('%s id=%s id_then_bold=%s no_id=%s plain=%s'):format(
    vim.fn.getline(row), tostring(a[1] == a[2]), tostring(a[3] == a[6] and a[3] ~= a[2]),
    tostring(a[4] == a[2]), tostring(a[5] ~= a[2]))
end
vim.fn.writefile(out, _G.arg[2])
vim.cmd('qa!')
"""


def case(sgr: str) -> bytes:
    return (f"\x1b[{sgr}:2::255:128:0mA\x1b[0m \x1b[{sgr};2;255;128;0mB\x1b[0m "
            f"\x1b[{sgr}:2::255:128:0;1mC\x1b[0m \x1b[{sgr}:2:255:128:0mD\x1b[0m E "
            f"\x1b[{sgr};2;255;128;0;1mF\x1b[0m\r\n").encode()


DATA = case("38") + case("48") + b"DONE\r\n"
EXPECTED = ["A B C D E F id=true id_then_bold=true no_id=true plain=true"] * 2


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        (tmp_path / "in.bin").write_bytes(DATA)
        (tmp_path / "check.lua").write_text(LUA)
        out = tmp_path / "out"
        env = editor_env(binary, SHELL="/bin/sh", LANG="C")
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-l", "check.lua", "in.bin", str(out)],
                              env=env, cwd=tmp, capture_output=True, text=True, timeout=60)
        return out.read_text().splitlines() if out.is_file() else [f"<exit {proc.returncode}> {proc.stderr[-200:]}"]


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("terminal_sgr_colour_space_id_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()).resolve()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if got != EXPECTED:
        print(f"terminal_sgr_colour_space_id_parity: FAIL\n  got  {got}\n  want {EXPECTED}")
        return 1
    note = "no v0.12.6 oracle"
    if ORACLE.is_file():
        want = run(ORACLE, None)
        if want != got:
            print(f"terminal_sgr_colour_space_id_parity: FAIL: nvim 0.12.6 {want} vs rvi {got}")
            return 1
        note = "matches nvim 0.12.6"
    print(f"terminal_sgr_colour_space_id_parity: ok ({note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
