#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity of the marks of a list of 1,200."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def run_probe(binary: Path, runtime: Path | None, is_rvim: bool) -> dict:
    lua = f"""
local api = vim.api
vim.o.columns = 100
vim.o.lines = 30
vim.o.swapfile = false

local buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(buf)
local lines = {{}}
for i = 1, 1500 do
  lines[i] = string.format('local item_%d = compute(%d, %d) -- diagnostic line', i, i, i + 1)
end
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
local uri = vim.uri_from_bufnr(buf)
vim.cmd('redraw!')

-- Test A: all 1,200 extmarks are there when set() returns
local ns_stage2 = api.nvim_create_namespace('ws2_stage2_test')
local big_diags = {{}}
for i = 0, 1199 do
  big_diags[i + 1] = {{
    lnum = i,
    col = 6,
    end_lnum = i,
    end_col = 12,
    severity = (i % 4) + 1,
    code = 'W' .. tostring(i % 20),
    source = 'stage2',
    message = 'Stage2 diag ' .. tostring(i),
  }}
end

vim.diagnostic.set(ns_stage2, buf, big_diags, {{ virtual_text = true, signs = true, underline = true }})
-- Invariant II: immediate vim.diagnostic.get() returns all 1,200
local immediate_get_count = #vim.diagnostic.get(buf, {{ namespace = ns_stage2 }})
local ns_info = vim.diagnostic.get_namespace(ns_stage2)
local ul_ns = ns_info.user_data.underline_ns
local vis_marks_immediate = ul_ns and #api.nvim_buf_get_extmarks(buf, ul_ns, {{ 0, 0 }}, {{ 29, -1 }}, {{}}) or 0

-- Invariant III: the marks far below the window are there too
api.nvim_win_set_cursor(0, {{ 900, 0 }})
vim.cmd('redraw!')
local scrolled_marks = ul_ns and #api.nvim_buf_get_extmarks(buf, ul_ns, {{ 890, 0 }}, {{ 910, -1 }}, {{}}) or 0

local final_ul_count = #api.nvim_buf_get_extmarks(buf, ul_ns, 0, -1, {{}})
local vt_ns = ns_info.user_data.virt_text_ns
local final_vt_count = vt_ns and #api.nvim_buf_get_extmarks(buf, vt_ns, 0, -1, {{}}) or 0
local sg_ns = ns_info.user_data.sign_ns
local final_sg_count = sg_ns and #api.nvim_buf_get_extmarks(buf, sg_ns, 0, -1, {{}}) or 0

-- Test B: M.hide() immediately after M.set() leaves nothing, now and later
vim.diagnostic.set(ns_stage2, buf, big_diags, {{ virtual_text = true, signs = true, underline = true }})
vim.diagnostic.hide(ns_stage2, buf)
vim.wait(100)
local after_hide_ul = ul_ns and #api.nvim_buf_get_extmarks(buf, ul_ns, 0, -1, {{}}) or 0

-- Test C: Non-bulk (<=500) is 100% synchronous
local small_diags = {{}}
for i = 0, 199 do
  small_diags[i + 1] = big_diags[i + 1]
end
api.nvim_win_set_cursor(0, {{ 1, 0 }})
vim.cmd('redraw!')
vim.diagnostic.set(ns_stage2, buf, small_diags, {{ virtual_text = true, signs = true, underline = true }})
local small_sync_ul = ul_ns and #api.nvim_buf_get_extmarks(buf, ul_ns, 0, -1, {{}}) or 0

vim.diagnostic.reset(ns_stage2, buf)

-- Test D (WS-B1): Rust bulk show (underline + signs without virtual_text) shrinking burst
-- (1,200 -> 50 -> 0 stale extmarks), multi-line fallback, and custom handler parity.
local ns_b1 = api.nvim_create_namespace('wsb1_bulk_test')
local b1_1200 = {{}}
for i = 0, 1199 do
  b1_1200[i + 1] = {{ lnum = i, col = 6, end_lnum = i, end_col = 12, severity = (i % 4) + 1, message = 'b1 ' .. i }}
end
api.nvim_win_set_cursor(0, {{ 1, 0 }})
vim.diagnostic.set(ns_b1, buf, b1_1200, {{ virtual_text = false, signs = true, underline = true }})
local b1_info = vim.diagnostic.get_namespace(ns_b1)
local b1_ul_ns = b1_info.user_data.underline_ns
local b1_sg_ns = b1_info.user_data.sign_ns
assert(vim.wait(3000, function()
  return #api.nvim_buf_get_extmarks(buf, b1_ul_ns, 0, -1, {{}}) == 1200
    and #api.nvim_buf_get_extmarks(buf, b1_sg_ns, 0, -1, {{}}) == 1200
end, 10), 'WS-B1 bulk show did not converge to 1200 ul+sg')

-- Replace 1,200 diagnostics (lines 0..1199) with 501 diagnostics ALL on line 0 (in viewport):
-- mode=1 must still clear all stale off-screen extmarks (lines >= 100 must have 0 ul & 0 sg).
local b1_501_vis = {{}}
for i = 0, 500 do
  b1_501_vis[i + 1] = {{ lnum = 0, col = 6, end_lnum = 0, end_col = 12, severity = 1, message = 'vis ' .. i }}
end
vim.diagnostic.set(ns_b1, buf, b1_501_vis, {{ virtual_text = false, signs = true, underline = true }})
assert(vim.wait(3000, function()
  return #api.nvim_buf_get_extmarks(buf, b1_ul_ns, {{ 100, 0 }}, -1, {{}}) == 0
    and #api.nvim_buf_get_extmarks(buf, b1_sg_ns, {{ 100, 0 }}, -1, {{}}) == 0
end, 10), 'WS-B1 501-in-viewport did not clear stale off-screen extmarks')
local b1_vis501_off_ul = #api.nvim_buf_get_extmarks(buf, b1_ul_ns, {{ 100, 0 }}, -1, {{}})
local b1_vis501_off_sg = #api.nvim_buf_get_extmarks(buf, b1_sg_ns, {{ 100, 0 }}, -1, {{}})

-- Shrink to 50 diagnostics: must clear all 1,150 stale off-screen extmarks!
local b1_50 = {{}}
for i = 0, 49 do
  b1_50[i + 1] = {{ lnum = i * 20, col = 6, end_lnum = i * 20, end_col = 12, severity = 1, message = 'shrink ' .. i }}
end
vim.diagnostic.set(ns_b1, buf, b1_50, {{ virtual_text = false, signs = true, underline = true }})
assert(vim.wait(3000, function()
  return #api.nvim_buf_get_extmarks(buf, b1_ul_ns, 0, -1, {{}}) == 50
    and #api.nvim_buf_get_extmarks(buf, b1_sg_ns, 0, -1, {{}}) == 50
end, 10), 'WS-B1 shrink did not clear stale extmarks')
local b1_shrink_ul = #api.nvim_buf_get_extmarks(buf, b1_ul_ns, 0, -1, {{}})
local b1_shrink_sg = #api.nvim_buf_get_extmarks(buf, b1_sg_ns, 0, -1, {{}})

-- Multi-line underline fallback + custom handler parity
local custom_hits = 0
vim.diagnostic.handlers.wsb1_custom = {{
  show = function(_, _, diags) custom_hits = custom_hits + #diags end,
  hide = function() end,
}}
local b1_ml = {{
  {{ lnum = 10, col = 2, end_lnum = 12, end_col = 8, severity = 2, message = 'multiline' }},
}}
vim.diagnostic.set(ns_b1, buf, b1_ml, {{ virtual_text = false, signs = true, underline = true, wsb1_custom = true }})
local b1_ml_ul = #api.nvim_buf_get_extmarks(buf, b1_ul_ns, 0, -1, {{}})
vim.diagnostic.handlers.wsb1_custom = nil
vim.diagnostic.reset(ns_b1, buf)

-- Bug #11: >500 diagnostics on 2,000-line buffer where off-screen line 1500 has non-ASCII (Korean).
-- Immediate scroll to line 1500 triggers flush_rust_show_ranges(mode=3) -> ok=false -> Lua fallback.
-- Line 1500 must still render both underline and sign (not dropped into flushed_ranges).
local b1_kr_buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(b1_kr_buf)
local b1_kr_lines = {{}}
for i = 1, 2000 do
  if i == 1500 then
    b1_kr_lines[i] = 'local 한글변수 = 1500'
  else
    b1_kr_lines[i] = string.format('local kr_%04d = %d', i, i)
  end
end
api.nvim_buf_set_lines(b1_kr_buf, 0, -1, false, b1_kr_lines)
vim.cmd('redraw!')
local ns_b1_kr = api.nvim_create_namespace('ws2_b1_nonascii_scroll')
local b1_kr_diags = {{}}
for i = 0, 1999 do
  b1_kr_diags[i + 1] = {{ lnum = i, col = 6, end_lnum = i, end_col = 12, severity = 1, message = 'kr ' .. i }}
end
vim.diagnostic.set(ns_b1_kr, b1_kr_buf, b1_kr_diags, {{ virtual_text = false, signs = true, underline = true }})
-- Immediately scroll to 1-based line 1500 (0-based 1499) before background mode=2 reaches it
api.nvim_win_set_cursor(0, {{ 1500, 0 }})
vim.cmd('normal! zz')
vim.cmd('redraw!')
local b1_kr_ns_info = vim.diagnostic.get_namespace(ns_b1_kr)
local b1_kr_ul_ns = b1_kr_ns_info.user_data.underline_ns
local b1_kr_sg_ns = b1_kr_ns_info.user_data.sign_ns
assert(vim.wait(3000, function()
  local u = b1_kr_ul_ns and #api.nvim_buf_get_extmarks(b1_kr_buf, b1_kr_ul_ns, {{ 1499, 0 }}, {{ 1499, -1 }}, {{}}) or 0
  local s = b1_kr_sg_ns and #api.nvim_buf_get_extmarks(b1_kr_buf, b1_kr_sg_ns, {{ 1499, 0 }}, {{ 1499, -1 }}, {{}}) or 0
  return u == 1 and s == 1
end, 10), 'WS-B1 non-ASCII scroll fallback did not render underline/sign on line 1500')
local b1_nonascii_scroll_ul = #api.nvim_buf_get_extmarks(b1_kr_buf, b1_kr_ul_ns, {{ 1499, 0 }}, {{ 1499, -1 }}, {{}})
local b1_nonascii_scroll_sg = #api.nvim_buf_get_extmarks(b1_kr_buf, b1_kr_sg_ns, {{ 1499, 0 }}, {{ 1499, -1 }}, {{}})
vim.diagnostic.reset(ns_b1_kr, b1_kr_buf)
api.nvim_set_current_buf(buf)
api.nvim_buf_delete(b1_kr_buf, {{ force = true }})

local ref_count = (vim.rvim and vim.rvim.diag_ref_count) and vim.rvim.diag_ref_count() or 0
print('PROBE_JSON=' .. vim.json.encode({{
  immediate_get_count = immediate_get_count,
  vis_marks_immediate_gt0 = vis_marks_immediate >= 25,
  scrolled_marks_gt0 = scrolled_marks >= 15,
  final_ul_count = final_ul_count,
  final_vt_count = final_vt_count,
  final_sg_count = final_sg_count,
  after_hide_ul = after_hide_ul,
  small_sync_ul = small_sync_ul,
  b1_shrink_ul = b1_shrink_ul,
  b1_shrink_sg = b1_shrink_sg,
  b1_vis501_off_ul = b1_vis501_off_ul,
  b1_vis501_off_sg = b1_vis501_off_sg,
  b1_ml_ul = b1_ml_ul,
  b1_custom_hits = custom_hits,
  b1_nonascii_scroll_ul = b1_nonascii_scroll_ul,
  b1_nonascii_scroll_sg = b1_nonascii_scroll_sg,
  ref_count_ok = (ref_count == 0),
}}))
vim.cmd('qa!')
"""
    with tempfile.TemporaryDirectory() as td:
        sf = Path(td) / "probe.lua"
        sf.write_text(lua)
        env = editor_env(binary)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        p = subprocess.run(
            [str(binary), "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-S", str(sf), "-c", "qa!"],
            capture_output=True,
            text=True,
            env=env,
            timeout=15,
        )
        assert p.returncode == 0, f"{binary} failed rc={p.returncode}:\n{p.stderr}\n{p.stdout}"
        for line in (p.stderr + "\n" + p.stdout).splitlines():
            if line.startswith("PROBE_JSON="):
                return json.loads(line[len("PROBE_JSON=") :])
        raise AssertionError(f"missing PROBE_JSON in output:\n{p.stderr}\n{p.stdout}")


def main() -> int:
    if len(sys.argv) < 2:
        print(f"usage: {sys.argv[0]} <rvi-binary>", file=sys.stderr)
        return 2
    rvi = Path(sys.argv[1]).resolve()
    assert ORACLE.exists(), f"missing pinned nvim 0.12.6 at {ORACLE}"
    want = run_probe(ORACLE, None, False)
    got = run_probe(rvi, ROOT / "runtime", True)
    assert got == want, f"WS2 Stage 1+2 parity mismatch:\ngot={json.dumps(got, indent=2)}\nwant={json.dumps(want, indent=2)}"
    print("PASS ws2_async_ingest_chunked_show_parity (exact match with nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
