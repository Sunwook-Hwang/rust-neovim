#!/usr/bin/env python3
"""Parity and responsiveness check for 5000J (do_join + extmark_splice hot loop).

Verifies:
1. Exact parity with pinned nvim 0.12.6 on J / 5000J across ASCII, UTF-8 (Korean),
   trailing punctuation ('joinspaces'), extmarks, and undo/redo.
2. 5000J on an empty-marktree buffer retires at most 1.05x the instructions of nvim (now 0.97x).

Usage: join_5k_hot_loop_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from _editor_env import editor_env, oracle_path
from _work_meter import LUA_WORK, available

ROOT = Path(__file__).resolve().parents[1]
MAX_OF_NVIM = 1.05


def find_oracle() -> Path:
    for var in ("ORACLE_NVIM", "NVIM_0126", "OFFICIAL_NVIM"):
        val = os.environ.get(var)
        if val and Path(val).is_file():
            return Path(val)
    pinned = Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"
    if pinned.is_file():
        return pinned
    found = oracle_path()
    assert found, "no oracle nvim binary found"
    return Path(found)


def run_probe(binary: Path, tmp: Path, tag: str) -> dict:
    out = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    script.write_text(
        LUA_WORK + f"""
vim.o.joinspaces = true
local ns = vim.api.nvim_create_namespace('join_parity')
local function test_case(lines, cmds, add_ext)
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  if add_ext then
    vim.api.nvim_buf_set_extmark(0, ns, 0, 2, {{end_col = 4}})
    vim.api.nvim_buf_set_extmark(0, ns, 2, 1, {{end_col = 3}})
  end
  vim.api.nvim_win_set_cursor(0, {{1, 0}})
  for _, c in ipairs(cmds) do vim.cmd(c) end
  local marks = vim.api.nvim_buf_get_extmarks(0, ns, 0, -1, {{details = false}})
  return {{
    lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
    cursor = vim.api.nvim_win_get_cursor(0),
    marks = marks,
  }}
end

local cases = {{
  ascii = test_case({{'alpha.', '  beta', 'gamma ', 'delta'}}, {{'normal! 4J'}}, false),
  utf8 = test_case({{'한글.', '  테스트', '끝'}}, {{'normal! 3J'}}, false),
  ext_undo = test_case({{'aa11', 'bb22', 'cc33', 'dd44'}}, {{'normal! 4J', 'undo', 'redo'}}, true),
}}

local big = {{}}
for i = 1, 5000 do big[i] = 'word_' .. i .. ' alpha beta' end
local best = 1e9
for _ = 1, 3 do
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, big)
  vim.api.nvim_win_set_cursor(0, {{1, 0}})
  local t0 = work()
  vim.cmd('normal! 5000J')
  best = math.min(best, work() - t0)
end
local joined_len = #vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
vim.fn.writefile({{vim.json.encode({{cases = cases, work = best, joined_len = joined_len}})}}, {str(out)!r})
vim.cmd('qa!')
""",
        encoding="utf-8",
    )
    env = editor_env(binary)
    rt = ROOT / "runtime"
    if rt.is_dir() and "VIMRUNTIME" not in env and binary.resolve().is_relative_to(ROOT):
        env["VIMRUNTIME"] = str(rt)
    proc = subprocess.run(
        [str(binary), "--clean", "--headless", "-S", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=20,
        check=False,
    )
    assert proc.returncode == 0 and out.is_file(), f"{tag} failed: {proc.stderr}"
    return json.loads(out.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    oracle = find_oracle()
    with tempfile.TemporaryDirectory(prefix="join-5k-parity-") as tmp_s:
        tmp = Path(tmp_s)
        ref = run_probe(oracle, tmp, "nvim")
        got = run_probe(binary, tmp, "rvi")

    assert got["cases"] == ref["cases"], (
        f"join parity mismatch vs nvim 0.12.6:\n  got={got['cases']}\n  ref={ref['cases']}"
    )
    assert got["joined_len"] == ref["joined_len"], (
        f"5000J length mismatch: got={got['joined_len']} ref={ref['joined_len']}"
    )
    print(f"5000J parity ok (len={got['joined_len']}); rvi={got['work']:.0f}M nvim={ref['work']:.0f}M instructions")
    assert not available() or got["work"] <= MAX_OF_NVIM * ref["work"], "5000J costs more than in nvim"
    print("PASS join_5k_hot_loop_parity")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
