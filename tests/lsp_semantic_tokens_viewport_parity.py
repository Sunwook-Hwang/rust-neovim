#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for LSP semantic_tokens viewport-lazy extmark count (3,000 lines / 12,000 tokens)."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def run_probe(binary: Path, runtime: Path | None) -> dict:
    lua = """
local api = vim.api
vim.o.columns = 100
vim.o.lines = 25
vim.o.swapfile = false

local buf = api.nvim_create_buf(true, false)
api.nvim_buf_set_name(buf, '/tmp/semtok_viewport_parity.lua')
api.nvim_set_current_buf(buf)
local lines = {}
for i = 1, 3000 do
  lines[i] = string.format('local fn_%04d = function(arg_%04d) return arg_%04d + %d end', i, i, i, i)
end
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
vim.bo[buf].filetype = 'text'
vim.bo[buf].fileformat = 'unix'
vim.cmd('redraw!')

-- Build 12,000 semantic tokens (4 tokens per line across 3,000 lines)
local data = {}
for l = 0, 2999 do
  -- 4 tokens per line: col 0 len 5, col 6 len 7, col 16 len 8, col 25 len 8
  local cols = { { 0, 5, 0, 0 }, { 6, 7, 1, 1 }, { 16, 8, 0, 0 }, { 25, 8, 2, 0 } }
  for ti, tok in ipairs(cols) do
    local dl = (ti == 1) and (l == 0 and 0 or 1) or 0
    local ds = (ti == 1) and tok[1] or (tok[1] - cols[ti - 1][1])
    data[#data + 1] = dl
    data[#data + 1] = ds
    data[#data + 1] = tok[2]
    data[#data + 1] = tok[3]
    data[#data + 1] = tok[4]
  end
end

require('vim.lsp.semantic_tokens')
local util = require('vim.lsp.util')
util.buf_versions[buf] = 1
local STHighlighter = vim.lsp._capability.all.semantic_tokens
local fake_client_id = 777
local fake_client = {
  id = fake_client_id,
  offset_encoding = 'utf-16',
  server_capabilities = {
    semanticTokensProvider = {
      legend = {
        tokenTypes = { 'keyword', 'function', 'parameter' },
        tokenModifiers = { 'declaration' },
      },
      full = true,
    },
  },
  supports_method = function() return false end,
  cancel_request = function() end,
}
local orig_get_client = vim.lsp.get_client_by_id
vim.lsp.get_client_by_id = function(id)
  if id == fake_client_id then return fake_client end
  return orig_get_client(id)
end

local ns = api.nvim_create_namespace('nvim.lsp.semantic_tokens:' .. fake_client_id)
local hl = setmetatable({
  bufnr = buf,
  augroup = api.nvim_create_augroup('ws2_st_vp_test', { clear = true }),
  client_state = {
    [fake_client_id] = {
      namespace = ns,
      supports_range = false,
      supports_delta = false,
      active_request = { request_id = 1, version = 1 },
      active_range_request = {},
      current_result = {},
      has_full_result = false,
    },
  },
}, STHighlighter)
STHighlighter.active[buf] = hl
local done = false
local co = coroutine.create(function()
  hl:process_response({ data = data, resultId = 'r1' }, fake_client, 1, 1, false)
  done = true
end)
local ok, err = coroutine.resume(co)
assert(ok, err)
assert(vim.wait(5000, function() return done end), 'process_response timed out')

local function semtok_extmark_count()
  return #api.nvim_buf_get_extmarks(buf, ns, 0, -1, {})
end

hl:on_win(0, 22)
local count_initial = semtok_extmark_count()

-- Second on_win on same viewport must not duplicate extmarks
hl:on_win(0, 22)
local count_redraw2 = semtok_extmark_count()

-- Scroll to lines 1490..1512 -> should lazily materialize only newly visible lines
hl:on_win(1490, 1512)
local count_after_scroll = semtok_extmark_count()

-- Bug #18: After buffer edit (version 1 -> 2) and 2nd full semanticTokens response,
-- namespace is cleared and visible lines MUST be re-highlighted (not skipped by stale fast_marked_lines).
util.buf_versions[buf] = 2
hl.client_state[fake_client_id].active_request = { request_id = 2, version = 2 }
local done2 = false
local co2 = coroutine.create(function()
  hl:process_response({ data = data, resultId = 'r2' }, fake_client, 2, 2, false)
  done2 = true
end)
local ok2, err2 = coroutine.resume(co2)
assert(ok2, err2)
assert(vim.wait(5000, function() return done2 end), 'process_response v2 timed out')
hl:on_win(0, 22)
local count_after_v2 = semtok_extmark_count()

-- Multiline semantic token (lines 5..34) scrolled across 3 disjoint viewports (0..11, 15..26, 25..36)
-- must produce exactly 1 extmark (no duplicates on scroll).
local ml_buf = api.nvim_create_buf(true, false)
local ml_lines = {}
for i = 1, 60 do
  ml_lines[i] = string.rep('x', 20)
end
api.nvim_buf_set_lines(ml_buf, 0, -1, false, ml_lines)
vim.bo[ml_buf].filetype = 'text'
util.buf_versions[ml_buf] = 1
local ml_ns = api.nvim_create_namespace('nvim.lsp.semantic_tokens:ml_test')
-- 1 multiline token starting at line 5, col 0, spanning 30 lines (30 * (20 + 1) - 1 = 629 chars)
local ml_data = { 5, 0, 629, 0, 0 }
local ml_hl = setmetatable({
  bufnr = ml_buf,
  augroup = api.nvim_create_augroup('ws2_st_ml_test', { clear = true }),
  client_state = {
    [fake_client_id] = {
      namespace = ml_ns,
      supports_range = false,
      supports_delta = false,
      active_request = { request_id = 1, version = 1 },
      active_range_request = {},
      current_result = {},
      has_full_result = false,
    },
  },
}, STHighlighter)
STHighlighter.active[ml_buf] = ml_hl
local ml_done = false
local ml_co = coroutine.create(function()
  ml_hl:process_response({ data = ml_data, resultId = 'r_ml' }, fake_client, 1, 1, false)
  ml_done = true
end)
local ml_ok, ml_err = coroutine.resume(ml_co)
assert(ml_ok, ml_err)
assert(vim.wait(5000, function() return ml_done end), 'ml process_response timed out')
ml_hl:on_win(0, 11)
ml_hl:on_win(15, 26)
ml_hl:on_win(25, 36)
local ml_mark_count = #api.nvim_buf_get_extmarks(ml_buf, ml_ns, 0, -1, {})

-- v0.4.1 #19: get_at_pos lazy materialize must sync `marked = true` for fast_marked_lines
local at_pos_marked = false
local at_pos_list = vim.lsp.semantic_tokens.get_at_pos(ml_buf, 0, 0) or {}
if #at_pos_list > 0 then
  at_pos_marked = at_pos_list[1].marked == true
end

-- v0.4.1 #18: fast_pending -> Lua fallback (e.g. LspTokenUpdate registered after initial fast on_win)
-- must clear Rust namespace before Lua fallthrough so extmarks are not duplicated.
local fb_buf = api.nvim_create_buf(false, true)
local fb_lines = {}
for i = 1, 10 do fb_lines[i] = 'local v = ' .. i end
api.nvim_buf_set_lines(fb_buf, 0, -1, false, fb_lines)
local fb_ns = api.nvim_create_namespace('st_fb_test')
local fb_data = {}
for i = 0, 4 do
  fb_data[#fb_data + 1] = (i == 0) and 0 or 1
  fb_data[#fb_data + 1] = 0
  fb_data[#fb_data + 1] = 5
  fb_data[#fb_data + 1] = 0
  fb_data[#fb_data + 1] = 0
end
local fb_hl = setmetatable({
  bufnr = fb_buf,
  client_state = {
    [1] = {
      namespace = fb_ns,
      version = 1,
      active_request = 1,
      current_result = {},
      has_full_result = false,
    },
  },
}, STHighlighter)
STHighlighter.active[fb_buf] = fb_hl
local fb_done = false
local fb_co = coroutine.create(function()
  fb_hl:process_response({ data = fb_data, resultId = 'r_fb' }, fake_client, 1, 1, false)
  fb_done = true
end)
assert(coroutine.resume(fb_co))
assert(vim.wait(5000, function() return fb_done end), 'fb process_response timed out')
fb_hl:on_win(0, 9)
local fb_before = #api.nvim_buf_get_extmarks(fb_buf, fb_ns, 0, -1, {})
local aug = api.nvim_create_augroup('v041_fb_test', { clear = true })
api.nvim_create_autocmd('LspTokenUpdate', { group = aug, callback = function() end })
fb_hl:on_win(0, 9)
local fb_after = #api.nvim_buf_get_extmarks(fb_buf, fb_ns, 0, -1, {})
api.nvim_del_augroup_by_id(aug)

print('PROBE_JSON=' .. vim.json.encode({
  count_initial = count_initial,
  count_redraw2 = count_redraw2,
  count_after_scroll = count_after_scroll,
  count_after_v2 = count_after_v2,
  ml_mark_count = ml_mark_count,
  at_pos_marked = at_pos_marked,
  fb_before = fb_before,
  fb_after = fb_after,
  lazy_bounded = (count_initial > 0 and count_initial < 500 and count_after_scroll > count_initial and count_after_scroll < 1000),
}))
vim.cmd('qa!')
"""
    with tempfile.TemporaryDirectory() as td:
        sf = Path(td) / "semtok.lua"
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
        raise AssertionError(f"missing PROBE_JSON:\n{p.stderr}\n{p.stdout}")


def main() -> int:
    if len(sys.argv) < 2:
        print(f"usage: {sys.argv[0]} <rvi-binary>", file=sys.stderr)
        return 2
    rvi = Path(sys.argv[1]).resolve()
    assert ORACLE.exists(), f"missing pinned nvim 0.12.6 at {ORACLE}"
    want = run_probe(ORACLE, None)
    got = run_probe(rvi, ROOT / "runtime")
    assert got == want, f"semantic_tokens viewport parity mismatch:\ngot={json.dumps(got, indent=2)}\nwant={json.dumps(want, indent=2)}"
    assert got["lazy_bounded"], f"expected lazy viewport extmarks, got {got}"
    print(f"PASS lsp_semantic_tokens_viewport_parity (exact match with nvim 0.12.6: initial={got['count_initial']}, after_scroll={got['count_after_scroll']})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
