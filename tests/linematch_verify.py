"""Verify linematch bit-parallel LCS and flat-tensor DP parity against baseline Neovim."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME = ROOT / "runtime"

LUA_PROBE = r"""
local results = {}

local function run_diff(name, a, b, opts)
  results[name] = vim.diff(a, b, opts)
end

-- 1. 2-way realistic code hunk (30x30) with and without ignore_whitespace
local a30, b30 = {}, {}
for i = 1, 30 do
  a30[i] = string.format("    let value_%02d = compute_item_score(ctx, item_%02d, %d); // old_%d", i, i, 10 + i, i % 7)
  local j = ((i * 7 + 3) % 30) + 1
  if i % 3 == 0 then
    b30[i] = string.format("    let value_%02d = compute_item_score(ctx, item_%02d, %d); // new_%d", i, i, 110 + i, i % 7)
  elseif i % 3 == 1 then
    b30[i] = string.format("        let result_%02d = update_record(state, entry_%02d, %d);", j, j, 10 + j)
  else
    b30[i] = string.format("    if check_threshold(value_%02d, limit_%02d) { return Err(code_%d); }", i, j, i)
  end
end
local sa30 = table.concat(a30, "\n") .. "\n"
local sb30 = table.concat(b30, "\n") .. "\n"

run_diff("hunk30_default", sa30, sb30, { result_type = "indices", linematch = 60 })
run_diff("hunk30_iwhite", sa30, sb30, { result_type = "indices", linematch = 60, ignore_whitespace = true })

-- 2. Long lines crossing 64B, 128B, and 800B boundaries + unterminated final line
local long_a = table.concat({
  string.rep("alpha_", 12) .. "endA",
  string.rep("beta_gamma_", 16) .. "midA",
  string.rep("z", 820) .. "tailA",
  "short_unterminated_a",
}, "\n")
local long_b = table.concat({
  string.rep("beta_gamma_", 16) .. "midB",
  string.rep("alpha_", 12) .. "endB",
  "   \t  short_unterminated_b",
  string.rep("z", 820) .. "tailB",
}, "\n")

run_diff("long_default", long_a, long_b, { result_type = "indices", linematch = 20 })
run_diff("long_iwhite", long_a, long_b, { result_type = "indices", linematch = 20, ignore_whitespace = true })

-- 3. Tie-heavy identical/empty lines
local tie_a = "a\n\nb\nc\na\n\n"
local tie_b = "\na\nc\nb\n\na\n"
run_diff("ties_default", tie_a, tie_b, { result_type = "indices", linematch = 20 })
run_diff("ties_iwhite", tie_a, tie_b, { result_type = "indices", linematch = 20, ignore_whitespace = true })

-- 4. 3-way :diffthis with diffopt+=linematch:40 (exercises populate_nbuf)
vim.cmd("set diffopt+=linematch:40")
local function make_diff_buf(lines)
  local buf = vim.api.nvim_create_buf(true, true)
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  return buf
end
local d1 = make_diff_buf({ "fn foo() {", "  let a = 1;", "  let b = 2;", "  let c = 3;", "}" })
local d2 = make_diff_buf({ "fn foo() {", "  let a = 10;", "  let c = 3;", "  let extra = 9;", "}" })
local d3 = make_diff_buf({ "fn foo() {", "  let b = 2;", "  let c = 30;", "}" })

vim.api.nvim_set_current_buf(d1)
vim.cmd("diffthis")
vim.cmd("vsplit")
vim.api.nvim_set_current_buf(d2)
vim.cmd("diffthis")
vim.cmd("vsplit")
vim.api.nvim_set_current_buf(d3)
vim.cmd("diffthis")
vim.cmd("diffupdate")

local filler = {}
for _, win in ipairs(vim.api.nvim_list_wins()) do
  local buf = vim.api.nvim_win_get_buf(win)
  local n = vim.api.nvim_buf_line_count(buf)
  local row_fill = {}
  for lnum = 1, n do
    row_fill[lnum] = vim.api.nvim_win_call(win, function()
      return vim.fn.diff_filler(lnum)
    end)
  end
  filler[#filler + 1] = row_fill
end
results["three_way_fillers"] = filler

vim.fn.writefile({ vim.json.encode(results) }, vim.env.LINEMATCH_VERIFY_OUT)
"""


def run_probe(nvim_bin: Path, runtime: Path | None) -> dict:
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        probe_path = tmp / "probe.lua"
        out_path = tmp / "out.json"
        probe_path.write_text(LUA_PROBE, encoding="utf-8")
        env = editor_env(nvim_bin)
        env["LINEMATCH_VERIFY_OUT"] = str(out_path)
        if runtime is not None and runtime.exists():
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run(
            [str(nvim_bin), "--clean", "-u", "NONE", "--headless", "-l", str(probe_path)],
            env=env,
            capture_output=True,
            text=True,
            timeout=30,
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"{nvim_bin} failed (rc={proc.returncode}):\nstdout: {proc.stdout}\nstderr: {proc.stderr}"
            )
        return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", type=Path, default=BIN)
    parser.add_argument("--baseline", type=Path, default=None)
    args = parser.parse_args()

    got = run_probe(args.bin, RUNTIME)
    assert len(got["hunk30_default"]) > 0, "expected non-empty hunk30_default hunks"
    assert len(got["hunk30_iwhite"]) > 0, "expected non-empty hunk30_iwhite hunks"
    assert len(got["three_way_fillers"]) == 3, "expected 3 diff windows"

    if args.baseline is not None:
        exp = run_probe(args.baseline, None)
        for key in sorted(exp.keys()):
            assert got.get(key) == exp[key], (
                f"parity mismatch on {key}:\n  got={got.get(key)}\n  exp={exp[key]}"
            )
        print("linematch_verify: OK (differential parity with baseline)")
    else:
        print("linematch_verify: OK")


if __name__ == "__main__":
    main()
