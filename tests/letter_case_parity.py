#!/usr/bin/env python3
"""tolower() and toupper() give what nvim 0.12.6 gives, for every letter of one to three bytes.

A run of letters of two bytes is converted without a look at each of them from the start. Some of these
have another case with one byte or with three, 'casemap' changes what happens to them, and broken text
ends the run. Letters are given one by one and in runs of mixed lengths.

Usage: letter_case_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

ROOT = Path(__file__).resolve().parents[1]
PROBE = r"""
local out = {}
local function hex(text) return (text:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function ask(tag, text)
  out[#out + 1] = tag .. ' ' .. hex(text) .. ' ' .. hex(vim.fn.tolower(text)) .. ' ' .. hex(vim.fn.toupper(text))
end
local mixed = { '\195\164\195\182\195\188', 'a\195\159B', '\196\176\196\177i', '\195\191\194\181\198\128\200\186\200\190',
  '\237\149\156\195\164\237\149\156', 'e\204\129\195\137', '\195', '\195\164\195', '\195x\195\164', '\164\195\164', '\192\128\195\132',
  '\193\129\195\132', '\223\191\224\160\128', '\225\186\158\195\159', '\195\164\240\144\144\128\195\132', ('\195\164\195\150'):rep(300), 'x' .. ('\208\150\208\182'):rep(99) .. '\255\195\132' }
for _, casemap in ipairs({ 'internal,keepascii', 'internal', '', 'keepascii' }) do
  vim.o.casemap = casemap
  for number = 1, 0xffff do
    if (number < 0xd800 or number > 0xdfff) and (number < 0x3000 or number % 97 == 0) then ask(casemap, vim.fn.nr2char(number)) end
  end
  for first = 0x80, 0x7ff, 13 do
    local run = {}
    for i = 0, 40 do run[i + 1] = vim.fn.nr2char(0x80 + (first * 7 + i * 29) % 0x780) end
    ask(casemap, table.concat(run))
  end
  for _, text in ipairs(mixed) do ask(casemap, text) end
end
vim.fn.writefile(out, 'answers')
vim.cmd('qa!')
"""


def answers(binary: str) -> list[str]:
    with same_directory() as home:
        (home / "probe.lua").write_text(PROBE)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-S", "probe.lua"],
            cwd=home,
            env=editor_env(binary, home),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=120,
            check=False,
        )
        found = home / "answers"
        assert found.exists(), f"{binary}: no answers, exit {done.returncode}: {done.stderr[-600:]}"
        return found.read_text(errors="backslashreplace").splitlines()


def main() -> int:
    binary = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi"
    ours, theirs = answers(str(binary.resolve())), answers(str(oracle_path()))
    if len(theirs) < 40000:
        print(f"FAIL letter_case_parity: nvim gave {len(theirs)} answers")
        return 1
    wrong = [(a, b) for a, b in zip(ours, theirs) if a != b]
    if wrong or len(ours) != len(theirs):
        for ours_at, theirs_at in wrong[:3]:
            print(f"rvim {ours_at[:300]}\nnvim {theirs_at[:300]}")
        print(f"FAIL letter_case_parity: {len(wrong)} of {len(theirs)} answers differ, {len(ours)} given")
        return 1
    print(f"PASS letter_case_parity ({len(theirs)} answers)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
