#!/usr/bin/env python3
"""Differential parity + 3,000-item timing test for batched vim.lsp.completion vs Neovim 0.12.6.

Covers:
  - 3,000-item realistic LSP response (fuzzy, fuzzy+nosort, prefix+ic/scs, empty prefix,
    textEdit start boundary, labelDetails, documentation, deprecated/tags, Color kind, snippets)
  - Equal-key unstable table.sort order parity (fuzzy, fuzzy+nosort, isIncomplete, non-fuzzy)
  - itemDefaults (editRange, insertTextFormat, data) and user_data parity
  - User `convert` (call count, call order, option mutation mid-loop) and `cmp` parity
  - Monkey-patched `vim.fn.matchfuzzypos` fallback (exact call count, arguments, and results)

Usage: lsp_completion_batch_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, pinned_nvim, same_directory

ROOT = Path(__file__).resolve().parents[1]

PROBE = r"""
local comp = require('vim.lsp.completion')
local fn = vim.fn

local handles
for i = 1, 60 do
  local n, v = debug.getupvalue(comp._lsp_to_complete_items, i)
  if n == 'buf_handles' then
    handles = v
    break
  end
end
assert(handles ~= nil, 'buf_handles upvalue missing')

local bufnr = vim.api.nvim_get_current_buf()

local function item_sig(c)
  local ud = c.user_data
  local lsp_ud = type(ud) == 'table' and type(ud.nvim) == 'table' and ud.nvim.lsp or nil
  local ci = lsp_ud and lsp_ud.completion_item or nil
  local te = ci and ci.textEdit or nil
  local te_start = te and (te.range and te.range.start.character or (te.insert and te.insert.start.character)) or ''
  local te_new = te and te.newText or ''
  local data_id = ci and type(ci.data) == 'table' and ci.data.id or (ci and ci.data or '')
  return table.concat({
    tostring(c.word),
    tostring(c.abbr),
    tostring(c.kind),
    tostring(c.menu),
    tostring(c.info),
    tostring(c.icase),
    tostring(c.dup),
    tostring(c.empty),
    tostring(c.abbr_hlgroup),
    tostring(c.kind_hlgroup),
    tostring(c._fuzzy_score),
    tostring(lsp_ud and lsp_ud.client_id),
    tostring(ci and ci.label),
    tostring(ci and ci.insertTextFormat),
    tostring(data_id),
    tostring(te_start),
    tostring(te_new),
  }, '\31')
end

local function full_sigs(list)
  local out = {}
  for i = 1, #list do
    out[i] = item_sig(list[i])
  end
  return out
end

local function digest_sigs(list)
  local sigs = full_sigs(list)
  local sample = {}
  for _, idx in ipairs({ 1, 2, 3, math.floor(#sigs / 2), #sigs - 1, #sigs }) do
    if idx >= 1 and idx <= #sigs then
      sample[#sample + 1] = idx .. ':' .. sigs[idx]
    end
  end
  return {
    count = #sigs,
    sha256 = fn.sha256(table.concat(sigs, '\30')),
    sample = sample,
  }
end

local out = {}

-- 1. Equal-key unstable table.sort order parity (fuzzy, fuzzy+nosort, isIncomplete, prefix)
local function make_equal_key_items()
  local items = {}
  for i = 1, 60 do
    local grp = math.floor((i - 1) / 15) + 1
    items[i] = {
      label = ('lbl_%02d'):format(i),
      filterText = ('alpha_grp%d'):format(grp),
      sortText = ('sort_%d'):format(grp),
      kind = (i % 10) + 1,
      data = { id = i },
    }
  end
  return items
end

local function id_order(list)
  local ids = {}
  for i = 1, #list do
    ids[i] = list[i].user_data.nvim.lsp.completion_item.data.id
  end
  return ids
end

vim.o.ignorecase = false
vim.o.smartcase = false
vim.o.completeopt = 'menuone,noinsert,fuzzy'
out.eq_fuzzy = id_order(comp._lsp_to_complete_items({ isIncomplete = false, items = make_equal_key_items() }, 'al', 3))
out.eq_fuzzy_incomplete = id_order(comp._lsp_to_complete_items({ isIncomplete = true, items = make_equal_key_items() }, 'al', 3))
vim.o.completeopt = 'menuone,noinsert,fuzzy,nosort'
out.eq_fuzzy_nosort = id_order(comp._lsp_to_complete_items({ isIncomplete = false, items = make_equal_key_items() }, 'al', 3))
vim.o.completeopt = 'menuone,noinsert'
out.eq_prefix = id_order(comp._lsp_to_complete_items({ isIncomplete = false, items = make_equal_key_items() }, 'al', 3))

-- 2. Rich features: itemDefaults, snippets, filterText, multiline textEdit, Color, deprecated/tags, labelDetails
local function make_rich_result()
  return {
    isIncomplete = false,
    itemDefaults = {
      editRange = {
        start = { line = 0, character = 4 },
        ['end'] = { line = 0, character = 7 },
      },
      insertTextFormat = 2,
      data = { from_default = true, id = 999 },
    },
    items = {
      {
        label = 'foo_snippet',
        filterText = 'foo_snippet',
        insertText = 'foo(${1:a}, ${2:b})',
        kind = 3,
        sortText = '01',
        labelDetails = { detail = '(a, b)', description = 'mod.lua' },
        documentation = { kind = 'markdown', value = 'snippet doc' },
      },
      {
        label = '•postfix_ins',
        filterText = 'foo_post',
        insertText = 'table.insert(x, $0)',
        kind = 15,
        sortText = '02',
      },
      {
        label = 'foo_multiline',
        insertTextFormat = 1,
        kind = 6,
        sortText = '03',
        textEdit = {
          newText = 'foo_first\r\nsecond_line',
          range = { start = { line = 0, character = 5 }, ['end'] = { line = 0, character = 7 } },
        },
        deprecated = true,
      },
      {
        label = 'foo_lf',
        insertTextFormat = 1,
        kind = 6,
        sortText = '04',
        textEdit = {
          newText = 'foo_line1\nline2',
          insert = { start = { line = 0, character = 4 }, ['end'] = { line = 0, character = 7 } },
          replace = { start = { line = 0, character = 4 }, ['end'] = { line = 0, character = 7 } },
        },
        tags = { 1 },
        documentation = 'plain doc',
      },
      {
        label = 'foo_color_hex',
        insertTextFormat = 1,
        kind = 16,
        sortText = '05',
        documentation = '#1a2b3c',
        data = { id = 50 },
      },
      {
        label = 'foo_color_rgb',
        insertTextFormat = 1,
        kind = 16,
        sortText = '06',
        documentation = 'rgb(10, 20, 30)',
      },
      {
        label = 'FooUpper',
        insertTextFormat = 1,
        kind = 2,
        sortText = '07',
        detail = 'upper fn',
      },
      {
        label = 'bar_nomatch',
        insertTextFormat = 1,
        kind = 1,
        sortText = '08',
      },
    },
  }
end

vim.o.completeopt = 'menuone,noinsert,fuzzy'
out.rich_fuzzy = full_sigs(comp._convert_results('let foo', 0, 7, 9, 4, nil, make_rich_result(), 'utf-16'))
out.rich_empty = full_sigs(comp._convert_results('let ', 0, 4, 9, 4, nil, make_rich_result(), 'utf-16'))
out.rich_dot = full_sigs(comp._convert_results('let .', 0, 5, 9, 4, nil, make_rich_result(), 'utf-16'))
vim.o.completeopt = 'menuone,noinsert'
vim.o.ignorecase = true
vim.o.smartcase = true
out.rich_ic_lower = full_sigs(comp._convert_results('let foo', 0, 7, 9, 4, nil, make_rich_result(), 'utf-16'))
out.rich_ic_upper = full_sigs(comp._convert_results('let Foo', 0, 7, 9, 4, nil, make_rich_result(), 'utf-16'))
vim.o.ignorecase = false
vim.o.smartcase = false

-- 3. User convert & cmp: call count, call order, option mutation mid-loop
local conv_log = {}
handles[bufnr] = {
  convert = function(item)
    conv_log[#conv_log + 1] = item.label
    return { abbr = 'cv:' .. item.label }
  end,
}
vim.o.completeopt = 'menuone,noinsert,fuzzy'
local conv_res = comp._lsp_to_complete_items({ isIncomplete = false, items = make_equal_key_items() }, 'al', 4)
out.convert_log = conv_log
out.convert_sigs = full_sigs(conv_res)

local mut_log = {}
handles[bufnr] = {
  convert = function(item)
    mut_log[#mut_log + 1] = item.label
    if #mut_log == 2 then
      vim.o.completeopt = 'menuone,noinsert'
    end
    return { abbr = 'm:' .. item.label }
  end,
}
vim.o.completeopt = 'menuone,noinsert,fuzzy'
local mut_res = comp._lsp_to_complete_items({ isIncomplete = false, items = make_equal_key_items() }, 'al', 4)
out.convert_mut_log = mut_log
out.convert_mut_sigs = full_sigs(mut_res)

local cmp_log = {}
local function user_cmp(a, b)
  cmp_log[#cmp_log + 1] = a.word .. '<' .. b.word
  return a.word > b.word
end
handles[bufnr] = { cmp = user_cmp }
vim.o.completeopt = 'menuone,noinsert,fuzzy'
local cmp_res = comp._lsp_to_complete_items({ isIncomplete = false, items = make_equal_key_items() }, 'al', 5)
out.cmp_pre_sort = id_order(cmp_res)
table.sort(cmp_res, user_cmp)
out.cmp_post_sort = id_order(cmp_res)
out.cmp_log_count = #cmp_log
out.cmp_log_sha = fn.sha256(table.concat(cmp_log, '\n'))
handles[bufnr] = nil

-- 4. Monkey-patched vim.fn.matchfuzzypos must be called identically
local mfp_calls = {}
local orig_mfp = vim.fn.matchfuzzypos
vim.fn.matchfuzzypos = function(list, pat, ...)
  mfp_calls[#mfp_calls + 1] = { #list, list[1], pat }
  return orig_mfp(list, pat, ...)
end
vim.o.completeopt = 'menuone,noinsert,fuzzy'
local mfp_items = {}
for i = 1, 25 do
  mfp_items[i] = {
    label = ('sym_%02d_%s'):format(i, i % 2 == 0 and 'alpha' or 'beta'),
    filterText = i % 3 == 0 and ('ft_alpha_' .. i) or nil,
    sortText = ('%02d'):format(i % 5),
    data = { id = i },
  }
end
local mfp_res = comp._lsp_to_complete_items({ isIncomplete = false, items = mfp_items }, 'al', 6)
vim.fn.matchfuzzypos = orig_mfp
out.mfp_calls = mfp_calls
out.mfp_sigs = full_sigs(mfp_res)

-- 5. 3,000-item realistic LSP response parity + timing
local big_items = {}
local kinds = { 2, 3, 5, 6, 7, 9, 10, 12, 14, 15, 21 }
for i = 1, 3000 do
  local grp = (i - 1) % 30
  local lbl = ('fn_mod%02d_handler_%04d'):format(grp, i)
  local it = {
    label = lbl,
    kind = kinds[(i % #kinds) + 1],
    detail = ('fn(arg_%d: i32) -> bool'):format(i % 13),
    sortText = ('%04d'):format(math.floor((i - 1) / 3)),
    filterText = (i % 5 == 0) and ('alt_fn_handler_' .. (i % 100)) or nil,
    insertText = (i % 7 == 0) and (lbl .. '()') or nil,
    deprecated = (i % 97 == 0) or nil,
    tags = (i % 89 == 0) and { 1 } or nil,
    labelDetails = (i % 4 == 0) and { detail = '(x)', description = 'core.lua' } or nil,
    documentation = (i % 6 == 0) and ('Doc for ' .. lbl) or nil,
    textEdit = (i % 3 == 0) and {
      newText = lbl,
      range = { start = { line = 0, character = 6 }, ['end'] = { line = 0, character = 10 } },
    } or nil,
    data = { id = i },
  }
  if i % 250 == 0 then
    it.insertTextFormat = 2
    it.insertText = lbl .. '(${1:x})'
  end
  big_items[i] = it
end
local big_result = { isIncomplete = false, items = big_items }

vim.o.completeopt = 'menuone,noinsert,fuzzy'
out.big_fuzzy = digest_sigs(comp._convert_results('local fn_h', 0, 10, 7, 6, nil, big_result, 'utf-16'))
vim.o.completeopt = 'menuone,noinsert,fuzzy,nosort'
out.big_fuzzy_nosort = digest_sigs(comp._convert_results('local fn_h', 0, 10, 7, 6, nil, big_result, 'utf-16'))
vim.o.completeopt = 'menuone,noinsert'
vim.o.ignorecase = true
vim.o.smartcase = true
out.big_prefix_ic = digest_sigs(comp._convert_results('local fn_m', 0, 10, 7, 6, nil, big_result, 'utf-16'))
out.big_prefix_sc = digest_sigs(comp._convert_results('local Fn_m', 0, 10, 7, 6, nil, big_result, 'utf-16'))
out.big_empty = digest_sigs(comp._convert_results('local ', 0, 6, 7, 6, nil, big_result, 'utf-16'))

-- Measure 3,000-item fuzzy _convert_results median over 5 runs (informational).
vim.o.completeopt = 'menuone,noinsert,fuzzy'
vim.o.ignorecase = false
vim.o.smartcase = false
local times = {}
for r = 1, 5 do
  local t0 = vim.uv.hrtime()
  local res = comp._convert_results('local fn_h', 0, 10, 7, 6, nil, big_result, 'utf-16')
  assert(#res > 0)
  times[r] = (vim.uv.hrtime() - t0) / 1e6
end
table.sort(times)
out.bench_3k_fuzzy_median_ms = times[3]

local f = assert(io.open('result.json', 'w'))
f:write(vim.json.encode(out))
f:close()
vim.cmd('qa!')
"""


def run_probe(binary: Path) -> dict:
    with same_directory() as home:
        (home / "probe.lua").write_text(
            "local ok, err = xpcall(function()\n"
            + PROBE
            + "\nend, debug.traceback)\n"
            + "if not ok then io.stderr:write('LUA_ERR: ' .. tostring(err) .. '\\n'); vim.cmd('cquit 1') end\n",
            encoding="utf-8",
        )
        env = editor_env(
            binary,
            home,
            XDG_CONFIG_HOME=str(home / "xdg_config"),
            XDG_DATA_HOME=str(home / "xdg_data"),
            XDG_STATE_HOME=str(home / "xdg_state"),
            XDG_CACHE_HOME=str(home / "xdg_cache"),
        )
        proc = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-S", "probe.lua"],
            cwd=home,
            env=env,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=120,
        )
        out_path = home / "result.json"
        assert proc.returncode == 0 and out_path.is_file(), (
            f"{binary} failed rc={proc.returncode}\nstderr:\n{proc.stderr[-1500:]}"
        )
        return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    oracle = Path(pinned_nvim()).resolve()
    want = run_probe(oracle)
    got = run_probe(rvi)

    rvi_ms = got.pop("bench_3k_fuzzy_median_ms")
    nvim_ms = want.pop("bench_3k_fuzzy_median_ms")

    assert got["big_fuzzy"]["count"] == 3000 or got["big_fuzzy"]["count"] > 2000, got["big_fuzzy"]
    assert len(got["mfp_calls"]) == 25, f"expected 25 per-item monkey-patch calls, got {len(got['mfp_calls'])}"

    diffs = []
    for key in sorted(want.keys() | got.keys()):
        if got.get(key) != want.get(key):
            diffs.append((key, got.get(key), want.get(key)))
    if diffs:
        for key, g, w in diffs[:5]:
            print(f"MISMATCH {key}:\n  rvim={json.dumps(g)[:600]}\n  nvim={json.dumps(w)[:600]}", file=sys.stderr)
        raise SystemExit(f"FAIL: {len(diffs)} case(s) differ from Neovim 0.12.6")

    print(f"# 3k fuzzy _convert_results median: rvim={rvi_ms:.2f}ms nvim={nvim_ms:.2f}ms")
    print("lsp_completion_batch_parity: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
