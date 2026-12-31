#!/usr/bin/env python3
"""Pinned nvim 0.12.6 differential parity for WS-A3 long-line SWAR/searchpair + WS-A1 TS cache."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def find_parser_rtp() -> Path | None:
    candidates = [
        ROOT / "build/deps-0.12.6/usr/lib/nvim",
        ROOT / "build/reovim/lib/nvim",
        ORACLE.parent.parent / "lib/nvim",
    ]
    for c in candidates:
        if (c / "parser").is_dir():
            return c
    return None


def run_probe(binary: Path, runtime: Path | None, parser_rtp: Path | None, tmp: Path, tag: str) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    rtp_line = f"vim.opt.rtp:prepend({json.dumps(str(parser_rtp))})\n" if parser_rtp else ""
    script.write_text(
        f"""
{rtp_line}local api = vim.api
local fn = vim.fn

vim.o.columns = 80
vim.o.lines = 24
vim.o.swapfile = false

local results = {{}}

local function screen_snapshot(max_row, max_col)
  local rows = {{}}
  for r = 1, max_row do
    local chars = {{}}
    for c = 1, max_col do
      chars[c] = fn.screenchar(r, c)
    end
    rows[r] = table.concat(chars, ',')
  end
  return rows
end

-- 1. Long line with ASCII, tabs, UTF-8 double-width (CJK), combining accents, control chars
local seg1 = string.rep('abcdefgh', 500) -- 4000 ASCII
local seg2 = '\\tfoo   bar\\t' .. 'e\\204\\129' .. '한글테스트' .. '\\001\\127'
local seg3 = string.rep('{{"id":1,"name":"item","ok":true}},', 200) -- ~6600 ASCII
local long_line = '{{' .. seg1 .. seg2 .. seg3 .. '}}'

local b1 = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b1)
api.nvim_buf_set_lines(b1, 0, -1, false, {{ long_line }})

for _, cfg in ipairs({{
  {{ name = 'wrap_nolist', wrap = true, list = false, lbr = false, bri = false }},
  {{ name = 'wrap_list', wrap = true, list = true, lbr = false, bri = false }},
  {{ name = 'nowrap_list', wrap = false, list = true, lbr = false, bri = false }},
  {{ name = 'wrap_lbr_bri', wrap = true, list = false, lbr = true, bri = true }},
}}) do
  vim.wo.wrap = cfg.wrap
  vim.wo.list = cfg.list
  vim.wo.linebreak = cfg.lbr
  vim.wo.breakindent = cfg.bri
  vim.wo.listchars = 'tab:>-,trail:.,multispace:+,eol:$'

  local case_res = {{}}
  for _, col in ipairs({{ 0, 3999, 4001, 4010, 4020, 4035, 8000, #long_line - 1 }}) do
    api.nvim_win_set_cursor(0, {{ 1, col }})
    vim.cmd('redraw!')
    local pos = api.nvim_win_get_cursor(0)
    local vcol = fn.virtcol('.')
    local view = fn.winsaveview()
    case_res[tostring(col)] = {{
      pos = pos,
      vcol = vcol,
      skipcol = view.skipcol,
      leftcol = view.leftcol,
      row1 = screen_snapshot(3, 80),
    }}
  end
  results[cfg.name] = case_res
end

-- 2. Edit in the middle of long line + undo parity
vim.wo.wrap = true
vim.wo.list = true
api.nvim_win_set_cursor(0, {{ 1, 5000 }})
vim.cmd('redraw!')
api.nvim_feedkeys('iHELLO_WORLD\\27', 'nx', false)
vim.cmd('redraw!')
results.post_edit = {{
  len = #api.nvim_buf_get_lines(b1, 0, 1, false)[1],
  cursor = api.nvim_win_get_cursor(0),
  vcol = fn.virtcol('.'),
  skipcol = fn.winsaveview().skipcol,
  snap = screen_snapshot(3, 80),
}}

-- 3. searchpairpos parity (single-line nested brackets + multi-line + skip expr + backward + stopline)
local b2 = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b2)
local nested = '{{' .. string.rep('[a{{b}}c]', 300) .. '}}'
api.nvim_buf_set_lines(b2, 0, -1, false, {{
  nested,
  'function test(a, (b + c))',
  '  return [1, [2, 3]]',
  'end',
}})

fn.cursor(1, 1)
local sp_fwd = fn.searchpairpos('{{', '', '}}', 'nW', '0', 1, 500)
fn.cursor(1, #nested)
local sp_bwd = fn.searchpairpos('{{', '', '}}', 'nbW', '0', 1, 500)
fn.cursor(1, 2)
local sp_brk = fn.searchpairpos('\\\\[', '', '\\\\]', 'nW', '0', 1, 500)
fn.cursor(2, 14)
local sp_paren = fn.searchpairpos('(', '', ')', 'nW', '', 4, 500)
-- With skip expression skipping col 18..24
fn.cursor(2, 14)
local sp_skip = fn.searchpairpos('(', '', ')', 'nW', 'col(".") == 24', 4, 500)
-- Unmatched with stopline
fn.cursor(2, 14)
local sp_stop = fn.searchpairpos('(', '', ')', 'nW', '0', 1, 500)

results.searchpair = {{
  fwd = sp_fwd,
  bwd = sp_bwd,
  brk = sp_brk,
  paren = sp_paren,
  skip = sp_skip,
  stop = sp_stop,
}}

-- 4. WS-A1 incremental TS viewport highlight cache parity across single-line & multi-line edits
local b3 = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(b3)
local lua_lines = {{
  'local M = {{}}',
  '--[[ multi-line',
  '     comment block ]]',
  'function M.add(a, b)',
  '  local x = a + b',
  '  local s = "hello"',
  '  return x',
  'end',
  'return M',
}}
api.nvim_buf_set_lines(b3, 0, -1, false, lua_lines)
vim.g._ts_force_sync_parsing = true
vim.treesitter.start(b3, 'lua')
vim.cmd('redraw!')

local function hl_snapshot(nrows)
  local out = {{}}
  for r = 1, nrows do
    local row = {{}}
    for c = 1, 40 do
      local a = fn.screenattr(r, c)
      row[c] = fn.synIDattr(a, 'name')
    end
    out[r] = row
  end
  return out
end

local ts_before = hl_snapshot(#lua_lines)
-- Redraw again (cache hit path)
vim.cmd('redraw!')
local ts_cached = hl_snapshot(#lua_lines)
-- Single-line edit on row 5 (1-based)
api.nvim_buf_set_lines(b3, 4, 5, false, {{ '  local x = a * b + 123' }})
vim.cmd('redraw!')
local ts_after_single = hl_snapshot(#lua_lines)
-- Break multi-line comment on row 2
api.nvim_buf_set_lines(b3, 1, 2, false, {{ '-- single comment now' }})
vim.cmd('redraw!')
local ts_after_multi = hl_snapshot(#lua_lines)

results.ts_cache = {{
  before = ts_before,
  cached = ts_cached,
  after_single = ts_after_single,
  after_multi = ts_after_multi,
}}

local f = assert(io.open({json.dumps(str(out_json))}, 'w'))
f:write(vim.json.encode(results))
f:close()
vim.cmd('qa!')
"""
    )

    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    cmd = [
        str(binary),
        "--clean",
        "-n",
        "--headless",
        "-u",
        "NONE",
        "-c",
        f"luafile {script}",
    ]
    res = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=60)
    if res.returncode != 0:
        raise RuntimeError(f"{tag} failed ({res.returncode}): {res.stderr}\n{res.stdout}")
    return json.loads(out_json.read_text())


def main() -> int:
    rvi = ROOT / "target/release/rvi"
    if not rvi.exists():
        print(f"SKIP: {rvi} not built", file=sys.stderr)
        return 1
    if not ORACLE.exists():
        print(f"SKIP: oracle {ORACLE} not found", file=sys.stderr)
        return 1
    parser_rtp = find_parser_rtp()
    with tempfile.TemporaryDirectory(prefix="wsa-parity-") as td:
        tmp = Path(td)
        oracle_data = run_probe(ORACLE, None, parser_rtp, tmp, "oracle")
        rvi_data = run_probe(rvi, ROOT / "runtime", parser_rtp, tmp, "rvi")

    mismatches = []
    for k in sorted(set(oracle_data) | set(rvi_data)):
        if oracle_data.get(k) != rvi_data.get(k):
            mismatches.append(k)
    if mismatches:
        print(f"FAIL: mismatches in sections: {mismatches}", file=sys.stderr)
        for k in mismatches:
            print(f"--- {k} oracle ---\n{json.dumps(oracle_data.get(k))[:400]}", file=sys.stderr)
            print(f"--- {k} rvi ---\n{json.dumps(rvi_data.get(k))[:400]}", file=sys.stderr)
        return 1
    print("PASS: wsa_longline_viewport_parity (4 wrap/list configs + edit + 6 searchpair + 4 TS cache phases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
