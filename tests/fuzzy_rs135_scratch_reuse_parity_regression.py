#!/usr/bin/env python3
"""Differential parity + per-candidate alloc counter regression for RS-135 (fuzzy scratch reuse).

Verifies:
1. `matchfuzzy()` and `matchfuzzypos()` over 3,000 candidates (multi-word pattern,
   sequence pattern, UTF-8 candidates) return identical results and match positions
   as official Neovim.
2. Per-candidate allocations (`xstrdup` + DP `allocate`) are <= 10 across
   3,000 candidates (on main, > 6,000 allocations).
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _mode_harness import lua_env  # noqa: E402
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]

PARITY_LUA = r'''
local ok, err = xpcall(function()
  local out_path = vim.env.OUT_JSON
  local res = {}

  local list = {}
  for i = 1, 3000 do
    if i % 50 == 0 then
      list[i] = string.format("src/core/foo_module_bar_%04d.rs", i)
    elseif i % 75 == 0 then
      list[i] = string.format("docs/alpha_item_guide_%04d.md", i)
    else
      list[i] = string.format("crates/util/candidate_symbol_%04d.rs", i)
    end
  end
  list[#list + 1] = "caf\xc3\xa9_bar_item"
  list[#list + 1] = "CAF\xc3\x89_foo_bar"

  res.multi_word = vim.fn.matchfuzzy(list, "foo bar", { limit = 15 })
  res.pos_match = vim.fn.matchfuzzypos(list, "alpha_item", { limit = 10 })
  res.seq_match = vim.fn.matchfuzzy(list, "foo_mod", { matchseq = 1, limit = 10 })
  res.utf8_match = vim.fn.matchfuzzy(list, "caf\xc3\xa9", { limit = 5 })

  vim.fn.writefile({ vim.json.encode(res) }, out_path)
end, debug.traceback)
if not ok then
  io.stderr:write("PARITY ERROR: " .. tostring(err) .. "\n")
  vim.cmd("cq!")
end
vim.cmd("qa!")
'''


def run_lua(binary: str, env: dict[str, str], script: Path, out_path: Path) -> dict:
    e = dict(env)
    e["OUT_JSON"] = str(out_path)
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-n", "-S", str(script)],
        env=e,
        capture_output=True,
        text=True,
        timeout=30,
    )
    if proc.returncode != 0 or not out_path.exists():
        raise RuntimeError(
            f"{binary} failed rc={proc.returncode}\nstdout:\n{proc.stdout}\nstderr:\n{proc.stderr}"
        )
    return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("pos_bin", nargs="?")
    ap.add_argument("--bin", dest="opt_bin")
    args = ap.parse_args()
    bin_arg = args.opt_bin or args.pos_bin
    if not bin_arg:
        ap.error("binary path required")

    rvi_bin = str(Path(bin_arg).resolve())
    nvim_bin = oracle_path()

    with tempfile.TemporaryDirectory(prefix="rs135-parity-") as td_str:
        td = Path(td_str).resolve()
        parity_lua = td / "parity.lua"
        parity_lua.write_text(PARITY_LUA, encoding="utf-8")

        rvi_env = lua_env()
        rvi_env["VIMRUNTIME"] = str(ROOT / "runtime")
        stats_path = td / "fuzzy_stats.json"
        rvi_env["RVI_FUZZY_STATS_PATH"] = str(stats_path)

        rvi_res = run_lua(rvi_bin, rvi_env, parity_lua, td / "rvi.json")
        assert len(rvi_res["multi_word"]) == 15, len(rvi_res["multi_word"])
        assert len(rvi_res["utf8_match"]) == 2, rvi_res["utf8_match"]

        assert stats_path.exists(), "RVI_FUZZY_STATS_PATH was not written"
        allocs = json.loads(stats_path.read_text(encoding="utf-8"))["per_call_allocs"]
        if allocs > 10:
            print(
                f"RS-135 FAIL: fuzzy per-candidate allocs={allocs} (expected <= 10)",
                file=sys.stderr,
            )
            return 1

        if nvim_bin:
            nvim_res = run_lua(nvim_bin, editor_env(nvim_bin), parity_lua, td / "nvim.json")
            if rvi_res != nvim_res:
                print("RS-135 PARITY MISMATCH:\nrvi:", rvi_res, "\nnvim:", nvim_res, file=sys.stderr)
                return 1

    print(f"PASS: fuzzy_rs135_scratch_reuse_parity_regression (RS-135, per_call_allocs={allocs})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
