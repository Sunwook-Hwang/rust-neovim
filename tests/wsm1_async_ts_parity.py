#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity + 100-iteration race/bwipeout stress test for WS-M1 async Tree-sitter parsing."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def find_parser_rtp() -> str:
    for candidate in (
        ORACLE.parent.parent / "lib/nvim",
        Path("/usr/local/lib/nvim"),
    ):
        if (candidate / "parser/lua.so").is_file():
            return str(candidate)
    raise AssertionError("could not find lua.so parser directory")


def run_probe(binary: Path, runtime: Path | None, parser_rtp: str | None, tmp: Path, tag: str, is_rvim: bool) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    rtp_line = f"vim.opt.runtimepath:append({json.dumps(parser_rtp)})" if parser_rtp else ""
    script.write_text(
        f"""
{rtp_line}
local api = vim.api
local fn = vim.fn
local ts = vim.treesitter
vim.o.columns = 100
vim.o.lines = 25
vim.o.swapfile = false
-- Past 'redrawtime' a parse ends without colors in both editors: a busy machine gets the time that it needs.
vim.o.redrawtime = 60000
vim.cmd('syntax off')

local function screen_row_attrs(row1, max_col)
  local attrs = {{}}
  for col1 = 1, max_col do
    local id = fn.screenattr(row1, col1)
    local name = id > 0 and fn.synIDattr(id, 'name') or ''
    attrs[col1] = name
  end
  return attrs
end

local function inspect_captures(buf, positions)
  local out = {{}}
  for i, pos in ipairs(positions) do
    local info = vim.inspect_pos(buf, pos[1], pos[2])
    local caps = {{}}
    for _, item in ipairs(info.treesitter or {{}}) do
      caps[#caps + 1] = {{ item.capture, item.lang, item.priority }}
    end
    out[i] = caps
  end
  return out
end

local function make_lua_lines(n, prefix)
  local lines = {{}}
  for i = 1, n do
    lines[i] = string.format('local %s_fn_%05d = function(x) return x + %d end -- comment %d', prefix, i, i, i)
  end
  return lines
end

-- 1. 20,000-line Lua buffer: initial async parse + 5,000-line paste + rapid gen 1->2->3 edits
local buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(buf)
api.nvim_buf_set_lines(buf, 0, -1, false, make_lua_lines(20000, 'init'))
ts.start(buf, 'lua')
local parser = ts.get_parser(buf, 'lua')

local t_open0 = vim.uv.hrtime()
vim.cmd('redraw!')
local open_redraw_ms = (vim.uv.hrtime() - t_open0) / 1e6

-- Wait for initial parse triggered by redraw! to finish
assert(vim.wait(10000, function() return parser:is_valid(true) end, 5), 'initial 20k parse timed out')
vim.cmd('redraw!')

-- 5,000-line paste at line 100, then rapid mid-parse edits (gen 1 -> gen 2 -> gen 3)
local paste_lines = make_lua_lines(5000, 'pasted')
api.nvim_buf_set_lines(buf, 100, 100, false, paste_lines)
vim.cmd('redraw!')
api.nvim_buf_set_lines(buf, 0, 1, false, {{ 'local GEN1_CONST = "hello"' }})
vim.cmd('redraw!')
api.nvim_buf_set_lines(buf, 0, 1, false, {{ 'local GEN2_CONST = "world"' }})
vim.cmd('redraw!')
api.nvim_buf_set_lines(buf, 0, 1, false, {{ 'local GEN3_FINAL = print(42) -- final' }})
vim.cmd('redraw!')

assert(vim.wait(10000, function() return parser:is_valid(true) end, 5), 'post-paste gen3 parse timed out')
-- The injected languages are parsed after the tree: the picture is that of a redraw which had nothing to wait for.
local highlighter, waited = ts.highlighter.active[buf], nil
repeat
  vim.cmd('redraw!')
  waited = highlighter.parsing
  vim.wait(20000, function() return not highlighter.parsing end, 1)
until not waited or highlighter.parsing

local final_line_count = api.nvim_buf_line_count(buf)
local final_caps = inspect_captures(buf, {{
  {{ 0, 0 }},      -- local
  {{ 0, 6 }},      -- GEN3_FINAL
  {{ 0, 19 }},     -- print
  {{ 0, 25 }},     -- 42
  {{ 0, 31 }},     -- comment
  {{ 100, 0 }},    -- pasted line 100 local
  {{ 100, 6 }},    -- pasted_fn_00001
  {{ 24999, 0 }},  -- last line local
}})
local final_top_attrs = {{
  screen_row_attrs(1, 38),
  screen_row_attrs(2, 40),
}}

-- 2. Synchronous :parse(true) fallback on 3,000-line buffer
local sync_buf = api.nvim_create_buf(true, false)
api.nvim_buf_set_lines(sync_buf, 0, -1, false, make_lua_lines(3000, 'sync'))
local sync_parser = ts.get_parser(sync_buf, 'lua')
local sync_trees = sync_parser:parse(true)
local sync_ok = (sync_trees ~= nil and #sync_trees == 1 and sync_parser:is_valid())
local sync_root_end = sync_trees[1]:root():end_()

-- 3. vim.g._ts_force_sync_parsing = true forces immediate synchronous return even with on_parse
vim.g._ts_force_sync_parsing = true
local fs_buf = api.nvim_create_buf(true, false)
api.nvim_buf_set_lines(fs_buf, 0, -1, false, make_lua_lines(3000, 'fsync'))
local fs_parser = ts.get_parser(fs_buf, 'lua')
local fs_cb_called = false
local fs_trees = fs_parser:parse(true, function(_, t) fs_cb_called = (t ~= nil and #t == 1) end)
local force_sync_ok = (fs_trees ~= nil and #fs_trees == 1 and fs_cb_called and fs_parser:is_valid())
vim.g._ts_force_sync_parsing = false

api.nvim_buf_delete(sync_buf, {{ force = true }})
api.nvim_buf_delete(fs_buf, {{ force = true }})
api.nvim_buf_delete(buf, {{ force = true }})

-- 4. Concurrency & safety stress: 100 iterations of open -> bg parse -> rapid edits -> :bwipeout!
local stress_iters = 0
if {str(is_rvim).lower()} then
  local stress_lines = make_lua_lines(2500, 'race')
  for iter = 1, 100 do
    local sb = api.nvim_create_buf(true, false)
    api.nvim_set_current_buf(sb)
    api.nvim_buf_set_lines(sb, 0, -1, false, stress_lines)
    ts.start(sb, 'lua')
    vim.cmd('redraw!')
    -- Rapid mid-parse edits
    api.nvim_buf_set_lines(sb, 0, 1, false, {{ 'local r1_' .. iter .. ' = 1' }})
    api.nvim_buf_set_lines(sb, 10, 11, false, {{ 'local r2_' .. iter .. ' = 2' }})
    api.nvim_buf_set_lines(sb, 20, 21, false, {{ 'local r3_' .. iter .. ' = 3' }})
    -- Immediately wipe buffer while background worker may still be parsing
    vim.cmd('bwipeout! ' .. sb)
    stress_iters = iter
  end
  -- Allow any in-flight worker job to observe cancellation and drain
  vim.wait(2000, function()
    return vim.rvim and vim.rvim.ts_parse_async_pending_count() == 0
  end, 5)
end
local pending_after_stress = (vim.rvim and vim.rvim.ts_parse_async_pending_count)
  and vim.rvim.ts_parse_async_pending_count() or 0

local out = {{
  final_line_count = final_line_count,
  final_caps = final_caps,
  final_top_attrs = final_top_attrs,
  sync_ok = sync_ok,
  sync_root_end = sync_root_end,
  force_sync_ok = force_sync_ok,
  rvim_open_redraw_ms = open_redraw_ms,
  rvim_stress_iters = stress_iters,
  rvim_pending_after_stress = pending_after_stress,
}}
fn.writefile({{ vim.json.encode(out) }}, {json.dumps(str(out_json))})
""",
        encoding="utf-8",
    )
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env.update(
        {
            "XDG_STATE_HOME": str(tmp / f"{tag}_state"),
            "XDG_DATA_HOME": str(tmp / f"{tag}_data"),
            "XDG_CACHE_HOME": str(tmp / f"{tag}_cache"),
            "TERM": "xterm-256color",
        }
    )
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    parser_rtp = find_parser_rtp()
    with tempfile.TemporaryDirectory(prefix="wsm1-async-ts-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", parser_rtp, tmp, "rvim", True)
        assert got["sync_ok"] is True, f"sync :parse(true) failed: {got}"
        assert got["force_sync_ok"] is True, f"_ts_force_sync_parsing failed: {got}"
        assert got["rvim_stress_iters"] == 100, f"stress loop incomplete: {got}"
        assert got["rvim_pending_after_stress"] == 0, (
            f"leaked async TS jobs after 100 bwipeout! iterations: {got['rvim_pending_after_stress']}"
        )

        if ORACLE.is_file():
            want = run_probe(ORACLE, None, None, tmp, "nvim", False)
            got_cmp = {k: v for k, v in got.items() if not k.startswith("rvim_")}
            want_cmp = {k: v for k, v in want.items() if not k.startswith("rvim_")}
            assert got_cmp == want_cmp, (
                f"WS-M1 async TS parity mismatch:\ngot={json.dumps(got_cmp, indent=2)}\n"
                f"want={json.dumps(want_cmp, indent=2)}"
            )
            print(
                f"PASS wsm1_async_ts_parity (exact match with nvim 0.12.6; "
                f"open_redraw={got['rvim_open_redraw_ms']:.2f}ms, stress=100/100, leaked=0)"
            )
        else:
            print("PASS wsm1_async_ts_parity (oracle not installed; rvim invariants + 100x stress PASS)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
