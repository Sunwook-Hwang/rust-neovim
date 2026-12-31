#!/usr/bin/env python3
"""Regression parity test for E37 vs E89 on modified buffer switches and deletes (P0 #15).

Verifies exact parity with Neovim 0.12.6 across the full matrix of:
- Buffer switch/open operations: `:bnext`, `:bprev`, `:buffer`, `:edit`, `:enew`,
  `nvim_win_set_buf`, plus force variants (`:bnext!`, `:buffer!`)
- Buffer delete/unload/wipe operations: `:bdelete`, `:bwipeout`, `:bunload`,
  plus force variants (`:bdelete!`, `:bwipeout!`, `:bunload!`)
- Option combinations: `nohidden`, `hidden`, `hidden + bufhidden=delete|unload|wipe`,
  `nohidden + bufhidden=hide`

Usage:
  python3 tests/buffer_no_write_e37_e89_parity.py [path/to/rvi]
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

local function reset_clean()
  vim.o.hidden = true
  vim.cmd("silent! %bwipeout!")
  vim.cmd("enew!")
end

local function run_case(name, hidden, bufhidden, action)
  reset_clean()
  vim.o.hidden = hidden
  vim.bo.bufhidden = bufhidden
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "dirty-" .. name })
  local cur = vim.api.nvim_get_current_buf()
  local other = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_buf_set_lines(other, 0, -1, false, { "other-" .. name })
  local ok, err = pcall(action, cur, other)
  local code = ""
  local msg = ""
  if not ok then
    msg = tostring(err)
    code = msg:match("E%d+") or "ERR"
  end
  results[#results + 1] = {
    name = name,
    ok = ok,
    code = code,
    has_e37 = msg:find("E37: No write since last change", 1, true) ~= nil,
    has_e89 = msg:find("E89: No write since last change for buffer ", 1, true) ~= nil,
  }
end

local opt_matrix = {
  { tag = "nohidden", hidden = false, bufhidden = "" },
  { tag = "hidden", hidden = true, bufhidden = "" },
  { tag = "hidden_bh_delete", hidden = true, bufhidden = "delete" },
  { tag = "hidden_bh_unload", hidden = true, bufhidden = "unload" },
  { tag = "hidden_bh_wipe", hidden = true, bufhidden = "wipe" },
  { tag = "nohidden_bh_hide", hidden = false, bufhidden = "hide" },
}

for _, opt in ipairs(opt_matrix) do
  run_case("bnext_" .. opt.tag, opt.hidden, opt.bufhidden, function()
    vim.cmd("bnext")
  end)
  run_case("bprev_" .. opt.tag, opt.hidden, opt.bufhidden, function()
    vim.cmd("bprev")
  end)
  run_case("buffer_" .. opt.tag, opt.hidden, opt.bufhidden, function(_, other)
    vim.cmd("buffer " .. other)
  end)
  run_case("win_set_buf_" .. opt.tag, opt.hidden, opt.bufhidden, function(_, other)
    vim.api.nvim_win_set_buf(0, other)
  end)
  run_case("edit_" .. opt.tag, opt.hidden, opt.bufhidden, function()
    vim.cmd("edit /tmp/rvim_e37_e89_parity_nonexistent_" .. opt.tag)
  end)
  run_case("enew_" .. opt.tag, opt.hidden, opt.bufhidden, function()
    vim.cmd("enew")
  end)
  run_case("bdelete_" .. opt.tag, opt.hidden, opt.bufhidden, function()
    vim.cmd("bdelete")
  end)
  run_case("bwipeout_" .. opt.tag, opt.hidden, opt.bufhidden, function()
    vim.cmd("bwipeout")
  end)
  run_case("bunload_" .. opt.tag, opt.hidden, opt.bufhidden, function()
    vim.cmd("bunload")
  end)
end

-- Force variants must succeed even when dirty + nohidden.
run_case("bnext_bang_nohidden", false, "", function()
  vim.cmd("bnext!")
end)
run_case("buffer_bang_nohidden", false, "", function(_, other)
  vim.cmd("buffer! " .. other)
end)
run_case("bdelete_bang_nohidden", false, "", function()
  vim.cmd("bdelete!")
end)
run_case("bwipeout_bang_nohidden", false, "", function()
  vim.cmd("bwipeout!")
end)
run_case("bunload_bang_nohidden", false, "", function()
  vim.cmd("bunload!")
end)

local f = assert(io.open(vim.env.RVIM_E37_OUT, "wb"))
f:write(vim.json.encode(results))
f:close()
vim.cmd("qa!")
"""


def probe(bin_path: str, is_rvi: bool) -> list[dict]:
    env = editor_env(bin_path)
    with tempfile.TemporaryDirectory(prefix="e37_e89_parity_") as td:
        td_path = Path(td)
        out_path = td_path / "out.json"
        lua_path = td_path / "probe.lua"
        lua_path.write_text(LUA_PROBE, encoding="utf-8")
        env["RVIM_E37_OUT"] = str(out_path)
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
        print(f"FAIL buffer_no_write_e37_e89_parity: missing rvi binary at {rvi_bin}", file=sys.stderr)
        return 1
    nvim_bin = find_nvim()
    if nvim_bin is None:
        print("FAIL buffer_no_write_e37_e89_parity: nvim binary not found", file=sys.stderr)
        return 1

    nvim_res = probe(nvim_bin, is_rvi=False)
    rvi_res = probe(rvi_bin, is_rvi=True)

    if len(nvim_res) != len(rvi_res):
        print(
            f"FAIL buffer_no_write_e37_e89_parity: case count mismatch nvim={len(nvim_res)} rvi={len(rvi_res)}",
            file=sys.stderr,
        )
        return 1

    mismatches = []
    for n, r in zip(nvim_res, rvi_res):
        if n != r:
            mismatches.append((n, r))

    if mismatches:
        print(f"FAIL buffer_no_write_e37_e89_parity: {len(mismatches)}/{len(nvim_res)} mismatches:", file=sys.stderr)
        for n, r in mismatches[:20]:
            print(f"  {n['name']}: nvim={n} vs rvi={r}", file=sys.stderr)
        return 1

    print(f"PASS buffer_no_write_e37_e89_parity ({len(nvim_res)}/{len(nvim_res)} cases matched Neovim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
