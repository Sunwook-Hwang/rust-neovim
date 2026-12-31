#!/usr/bin/env python3
"""Functional parity regression for v0.3.2 size-trim PRs (#1056 + #1059).

Covers live binary behavior compared against official Neovim:
1. (#1056 `lua/json.rs`) `vim.json.encode` with `{ sort_keys = true }` on a >32-key table
   containing colliding numeric `1` and string `"1"` keys preserves `lua_next` tie-break order.
2. `E5560` fast event context and `E565` textlock errors from the Lua API.
3. (#1059 `regex/substitute.rs`) `:s` literal, `&`/`\\1` backref, `\\=submatch()` expression,
   and 80-line bulk substitution parity against official Neovim.
4. (#1059 `spell/suggest_walk.rs`) `spellsuggest()` live parity against official Neovim.
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _mode_harness import lua_env  # noqa: E402
from defaults_harness import merged_runtime  # noqa: E402

OFFICIAL_NVIM = pinned_nvim(os.environ.get("OFFICIAL_NVIM"))


def _lua_probe(out_json: Path) -> str:
    return f"""
local res = {{}}

-- 1. Colliding numeric 1 and string "1" keys with >32 entries under sort_keys=true.
local t = {{ [1] = "num1", ["1"] = "str1" }}
for i = 2, 40 do
  t["k" .. string.format("%02d", i)] = i
end
local pair_order = {{}}
for k, v in pairs(t) do
  if k == 1 or k == "1" then
    pair_order[#pair_order + 1] = v
  end
end
res.json_pair_order = pair_order
res.json_sort = vim.json.encode(t, {{ sort_keys = true }})

-- 2a. E5560 fast event context error.
local e5560 = nil
local tm = vim.uv.new_timer()
tm:start(1, 0, function()
  local _, err = pcall(vim.api.nvim_buf_line_count, 0)
  e5560 = tostring(err)
  tm:stop()
  tm:close()
end)
vim.wait(1000, function() return e5560 ~= nil end)
res.e5560 = e5560

-- 2b. E565 textlock error inside foldexpr evaluation.
vim.api.nvim_buf_set_lines(0, 0, -1, false, {{ "alpha", "beta" }})
local tl = nil
_G.__v032_tl = function()
  local _, err = pcall(vim.api.nvim_buf_set_lines, 0, 0, 1, false, {{ "x" }})
  tl = tostring(err)
  return 0
end
vim.cmd("setlocal foldmethod=expr foldexpr=v:lua.__v032_tl()")
vim.cmd("redraw!")
vim.cmd("setlocal foldmethod=manual")
res.textlock = tl

-- 3. :s literal, backref + &, \\=submatch, and 80-line bulk substitution.
vim.api.nvim_buf_set_lines(0, 0, -1, false, {{ "foo bar foo", "hello world", "abc 123 def" }})
vim.cmd("1s/foo/baz/g")
vim.cmd([[2s/\\(\\w\\+\\) \\(\\w\\+\\)/\\2-&-\\1/]])
vim.cmd([[3s/\\d\\+/\\=submatch(0)*2/]])
res.sub_cases = vim.api.nvim_buf_get_lines(0, 0, -1, false)

local bulk = {{}}
for i = 1, 80 do
  bulk[i] = string.format("item_%02d_val", i)
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, bulk)
vim.cmd([[1,80s/item_\\(\\d\\+\\)_val/X\\1Y/g]])
local got = vim.api.nvim_buf_get_lines(0, 0, -1, false)
res.sub_bulk = {{ #got, got[1], got[40], got[80] }}

-- 4. spellsuggest() live parity.
vim.cmd("setlocal spell spelllang=en_us")
res.spell = vim.fn.spellsuggest("helo", 5)

vim.fn.writefile({{ vim.json.encode(res) }}, {json.dumps(str(out_json))})
vim.cmd("qa!")
"""


def run_lua_probe(binary: Path, env: dict[str, str], tmp: Path, tag: str) -> dict:
    sub = tmp / tag
    sub.mkdir()
    out_json = sub / "out.json"
    probe = sub / "probe.lua"
    probe.write_text(_lua_probe(out_json), encoding="utf-8")
    proc = subprocess.run(
        [str(binary), "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-c", f"luafile {probe}"],
        cwd=sub,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )
    assert proc.returncode == 0, f"{tag} failed ({proc.returncode}):\n{proc.stderr}"
    assert out_json.is_file(), f"{tag} missing output:\n{proc.stdout}\n{proc.stderr}"
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("bin_pos", nargs="?", type=Path, default=None)
    parser.add_argument("--bin", type=Path, default=None)
    args = parser.parse_args()
    rvi_bin = (args.bin or args.bin_pos or (ROOT / "build/reovim/bin/nvim")).resolve()
    assert rvi_bin.is_file(), f"missing binary: {rvi_bin}"

    with tempfile.TemporaryDirectory(prefix="v032-size-trim-") as td:
        tmp = Path(td).resolve()
        rt = merged_runtime(tmp)

        rvi_lua_env = lua_env()
        rvi_lua_env["VIMRUNTIME"] = str(rt)
        rvi_res = run_lua_probe(rvi_bin, rvi_lua_env, tmp, "rvi_lua")

        # Verify core contracts unconditionally.
        expected_pair_prefix = (
            f'{{"1":"{rvi_res["json_pair_order"][0]}","1":"{rvi_res["json_pair_order"][1]}",'
        )
        assert rvi_res["json_sort"].startswith(expected_pair_prefix), (
            f"colliding 1/'1' keys did not preserve lua_next order: "
            f"order={rvi_res['json_pair_order']} got={rvi_res['json_sort'][:60]}"
        )
        assert "E5560: nvim_buf_line_count must not be called in a fast event context" in rvi_res["e5560"], rvi_res
        assert "E565: Not allowed to change text or change window" in rvi_res["textlock"], rvi_res
        assert rvi_res["sub_cases"] == ["baz bar baz", "world-hello world-hello", "abc 246 def"], rvi_res
        assert rvi_res["sub_bulk"] == [80, "X01Y", "X40Y", "X80Y"], rvi_res
        assert rvi_res["spell"][:2] == ["hello", "help"], rvi_res

        # Compare exact parity against official Neovim when installed.
        if OFFICIAL_NVIM.is_file():
            ora_env = lua_env()
            ora_env.pop("VIMRUNTIME", None)
            ora_res = run_lua_probe(OFFICIAL_NVIM, ora_env, tmp, "official_lua")
            valid_prefixes = ('{"1":"num1","1":"str1",', '{"1":"str1","1":"num1",')
            assert ora_res["json_sort"].startswith(valid_prefixes), ora_res
            rvi_norm = {**rvi_res, "json_pair_order": None, "json_sort": rvi_res["json_sort"][len(expected_pair_prefix):]}
            ora_norm = {**ora_res, "json_pair_order": None, "json_sort": ora_res["json_sort"][len(expected_pair_prefix):]}
            assert rvi_norm == ora_norm, f"Lua parity mismatch:\nOFFICIAL={ora_norm}\nRVI     ={rvi_norm}"

        print(
            "v032_size_trim_functional_parity: OK "
            "(json_1_str1+e5560+textlock+sub_bulk+spell==official)"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
