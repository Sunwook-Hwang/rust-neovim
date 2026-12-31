#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity regression test for Bug #45:
matchfuzzy / matchfuzzypos / matchfuzzy_str combining-mark and grapheme-cluster handling."""

import json
import os
from pathlib import Path
import subprocess
import sys

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

LUA = r"""
local acute = "\204\129" -- U+0301 COMBINING ACUTE ACCENT
local grave = "\204\128" -- U+0300 COMBINING GRAVE ACCENT
local circumflex = "\204\130" -- U+0302 COMBINING CIRCUMFLEX ACCENT
local man_zwj_woman = "\240\159\145\168\226\128\141\240\159\145\169"
local woman = "\240\159\145\169"

local out = {
  -- Bug #45 repro: combining mark alone must NOT match a base+combining cluster
  bug45_pos = vim.fn.matchfuzzypos({ "a" .. acute .. "b" }, acute),
  bug45_mat = vim.fn.matchfuzzy({ "a" .. acute .. "b" }, acute),
  bug45_multiword = vim.fn.matchfuzzypos({ "a" .. acute .. "b" }, "a " .. acute),
  bug45_matchseq = vim.fn.matchfuzzypos({ "a" .. acute .. "b" }, acute, { matchseq = 1 }),
  -- Standalone leading combining mark IS its own cluster base
  leading_comb_pos = vim.fn.matchfuzzypos({ acute .. "b" }, acute),
  leading_comb_mat = vim.fn.matchfuzzy({ acute .. "b" }, acute),
  -- Base+combining in needle vs base+combining or plain base in haystack
  base_comb_both = vim.fn.matchfuzzypos({ "a" .. acute .. "b" }, "a" .. acute),
  base_only_needle = vim.fn.matchfuzzypos({ "a" .. acute .. "b" }, "a"),
  comb_needle_plain_hay = vim.fn.matchfuzzypos({ "ab" }, "a" .. acute),
  diff_comb_marks = vim.fn.matchfuzzypos({ "a" .. acute .. "b" }, "a" .. circumflex .. "b"),
  exact_comb = vim.fn.matchfuzzypos({ "a" .. acute }, "a" .. acute),
  -- Multiple combining marks in haystack
  multi_comb_miss = vim.fn.matchfuzzypos({ "a" .. acute .. grave .. "b" }, grave),
  multi_comb_hit = vim.fn.matchfuzzypos({ "a" .. acute .. grave .. "b" }, "ab"),
  -- ZWJ grapheme cluster: trailing emoji inside cluster must not match standalone
  zwj_miss = vim.fn.matchfuzzypos({ "a" .. man_zwj_woman .. "b" }, woman),
  -- Multi-candidate ordering with combining marks
  mixed_list = vim.fn.matchfuzzypos(
    { "a" .. acute .. "b", acute .. "x", "xyz", "a" .. grave .. "b" },
    acute
  ),
  -- Case parity
  upper_in_lower = vim.fn.matchfuzzypos({ "a" }, "A"),
  lower_in_upper = vim.fn.matchfuzzypos({ "A" }, "a"),
  accent_upper_in_lower = vim.fn.matchfuzzypos({ "é" }, "É"),
  accent_lower_in_upper = vim.fn.matchfuzzypos({ "É" }, "é"),
}

io.stdout:write(vim.json.encode(out))
"""


def run_probe(binary: Path, runtime: Path | None) -> dict:
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--clean", "-i", "NONE", "--headless", "-u", "NONE", "-c", "lua " + LUA, "-c", "qa!"],
        capture_output=True,
        text=True,
        env=env,
        timeout=15,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"{binary} failed (rc={proc.returncode}): {proc.stderr}")
    return json.loads(proc.stdout)


def main() -> int:
    cand = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "build/reovim-verify/bin/nvim"
    if not cand.exists():
        print(f"candidate binary not found: {cand}", file=sys.stderr)
        return 2
    if not ORACLE.exists():
        print(f"oracle binary not found: {ORACLE}", file=sys.stderr)
        return 2

    expected = run_probe(ORACLE, None)
    actual = run_probe(cand, ROOT / "runtime")

    mismatches = []
    for k in sorted(expected):
        if actual.get(k) != expected[k]:
            mismatches.append((k, expected[k], actual.get(k)))

    if mismatches:
        for k, exp, act in mismatches:
            print(f"MISMATCH {k}:\n  nvim 0.12.6: {exp!r}\n  rvim:        {act!r}", file=sys.stderr)
        return 1

    print(f"PASS matchfuzzy_combining_parity_bug45 ({len(expected)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
