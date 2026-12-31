#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for WS1 native Rust Treesitter injection matcher."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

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


def run_probe(
    binary: Path, runtime: Path | None, parser_rtp: Path | None, tmp: Path, tag: str, is_rvim: bool
) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    rtp_line = f"vim.opt.rtp:prepend({json.dumps(str(parser_rtp))})\n" if parser_rtp else ""
    script.write_text(
        f"""
{rtp_line}local api = vim.api
local fn = vim.fn
local ts = vim.treesitter

vim.o.columns = 100
vim.o.lines = 40
vim.o.swapfile = false

local function dump_children(parser)
  local out = {{}}
  for lang, child in pairs(parser:children()) do
    local regions = child:included_regions()
    local regs = {{}}
    for i, reg in ipairs(regions) do
      local rlist = {{}}
      for j, r in ipairs(reg) do
        rlist[j] = {{ r[1], r[2], r[3], r[4], r[5], r[6] }}
      end
      regs[i] = rlist
    end
    out[lang] = regs
  end
  return out
end

local function inspect_caps(buf, positions)
  local out = {{}}
  for i, pos in ipairs(positions) do
    local info = vim.inspect_pos(buf, pos[1], pos[2])
    local caps = {{}}
    for _, item in ipairs(info.treesitter or {{}}) do
      caps[#caps + 1] = {{ item.lang, item.capture }}
    end
    table.sort(caps, function(a, b)
      if a[1] ~= b[1] then return a[1] < b[1] end
      return a[2] < b[2]
    end)
    out[i] = caps
  end
  return out
end

local function screen_row_attrs(row1, max_col)
  local attrs = {{}}
  for c = 1, max_col do
    local a = fn.screenattr(row1, c)
    attrs[c] = {{ a > 0 and 1 or 0, fn.synIDattr(a, 'name') }}
  end
  return attrs
end

-- 1. Standard Lua injections (vim, c, query via #any-of?, #eq?, #lua-match?) + non-matching calls
local lua_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(lua_buf)
api.nvim_buf_set_lines(lua_buf, 0, -1, false, {{
  'local x = print("not an injection")',
  'vim.cmd("set number")',
  'ffi.cdef("int foo(int a);")',
  'vim.treesitter.query.parse("lua", "(identifier) @variable")',
  'local q = [[;; query',
  '(identifier) @var]]',
}})
local lua_parser = ts.get_parser(lua_buf, 'lua')
lua_parser:parse(true)
ts.start(lua_buf, 'lua')
vim.cmd('redraw!')

local rvim_lua_used_rust_inj = false
if {str(is_rvim).lower()} then
  local iq = lua_parser._injection_query
  rvim_lua_used_rust_inj = (iq ~= nil and iq._rust_inj_plan ~= nil and iq._rust_inj_plan ~= false)
end

local lua_children = dump_children(lua_parser)
local lua_caps = inspect_caps(lua_buf, {{
  {{ 0, 17 }},  -- regular string
  {{ 1, 9 }},   -- vim.cmd -> vim injection
  {{ 2, 10 }},  -- ffi.cdef -> c injection
  {{ 3, 36 }},  -- query.parse -> query injection
}})
local lua_attrs = {{
  screen_row_attrs(2, 22),
  screen_row_attrs(3, 28),
}}

-- Edit inside injected vim.cmd string, then :undo
api.nvim_buf_set_text(lua_buf, 1, 13, 1, 19, {{ 'relativenumber' }})
lua_parser:parse(true)
vim.cmd('redraw!')
local lua_children_edited = dump_children(lua_parser)
local lua_attrs_edited = screen_row_attrs(2, 30)

vim.cmd('silent! undo')
lua_parser:parse(true)
vim.cmd('redraw!')
local lua_children_undone = dump_children(lua_parser)
local lua_attrs_undone = screen_row_attrs(2, 22)

-- 2. Markdown injections (combined, include-children, #offset!, @injection.language, markdown_inline)
local md_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(md_buf)
api.nvim_buf_set_lines(md_buf, 0, -1, false, {{
  '# Title',
  'Hello *world* and `code`',
  '```lua',
  'local X = 1',
  '```',
  '```c',
  'int y = 2;',
  '```',
}})
local md_parser = ts.get_parser(md_buf, 'markdown')
md_parser:parse(true)
ts.start(md_buf, 'markdown')
vim.cmd('redraw!')
local rvim_md_used_rust_inj = false
if {str(is_rvim).lower()} then
  local iq = md_parser._injection_query
  rvim_md_used_rust_inj = (iq ~= nil and iq._rust_inj_plan ~= nil and iq._rust_inj_plan ~= false)
end
local md_children = dump_children(md_parser)
local md_caps = inspect_caps(md_buf, {{
  {{ 1, 7 }},
  {{ 3, 6 }},
  {{ 6, 4 }},
}})

-- 3. C self-injection (#set! injection.self)
local c_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(c_buf)
api.nvim_buf_set_lines(c_buf, 0, -1, false, {{
  '#define ADD(a, b) ((a) + (b))',
}})
local c_parser = ts.get_parser(c_buf, 'c')
c_parser:parse(true)
local c_children = dump_children(c_parser)

-- 4. Custom injection query with custom predicate (automatic fallback)
local custom_pred_hits = 0
ts.query.add_predicate('ws1-inj-pred?', function(match, _, bufnr, pred)
  custom_pred_hits = custom_pred_hits + 1
  local nodes = match[pred[2]]
  return nodes and #nodes > 0 and ts.get_node_text(nodes[1], bufnr) == 'my_eval'
end, {{ force = true }})
ts.query.set('lua', 'injections', [[
  ((function_call
    name: (identifier) @_fn
    arguments: (arguments (string content: _ @injection.content)))
    (#ws1-inj-pred? @_fn)
    (#set! injection.language "vim"))
]])
local cust_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(cust_buf)
api.nvim_buf_set_lines(cust_buf, 0, -1, false, {{
  'my_eval("echo 1")',
  'other_fn("echo 2")',
}})
local cust_parser = ts.get_parser(cust_buf, 'lua')
cust_parser:parse(true)
local cust_children = dump_children(cust_parser)
ts.query.set('lua', 'injections', nil)

-- 5. Monkey-patch Query.iter_matches fallback
local mp_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(mp_buf)
api.nvim_buf_set_lines(mp_buf, 0, -1, false, {{
  'vim.cmd("set list")',
}})
local mp_parser = ts.get_parser(mp_buf, 'lua')
local iq = mp_parser._injection_query
local orig_im = iq.iter_matches
local im_wrap_calls = 0
iq.iter_matches = function(self_q, ...)
  im_wrap_calls = im_wrap_calls + 1
  return orig_im(self_q, ...)
end
mp_parser:parse(true)
iq.iter_matches = orig_im

-- 6. Regression: entire_document_range (2^32 - 1) clamping + cross-block #eq? @a @b + GC-stop rapid edits
local ed_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(ed_buf)
api.nvim_buf_set_lines(ed_buf, 0, -1, false, {{
  'local header = 1',
  'vim.cmd([[set number]])',
  'local tail = 2',
}})
local ed_parser = ts.get_parser(ed_buf, 'lua')
ed_parser:parse({{ 1, 0, 2^32 - 1, 0 }})
local ed_has_vim = ed_parser:children()['vim'] ~= nil

local big = {{ 'local function outer()', '  local same_name = 1' }}
for i = 3, 2500 do
  big[i] = '  -- pad ' .. tostring(i) .. ' ' .. string.rep('z', 80)
end
big[2501] = '  return same_name'
big[2502] = 'end'
local eq_buf = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(eq_buf, 0, -1, false, big)
ts.query.set('lua', 'injections', [[
  ((function_declaration
    body: (block
      (variable_declaration (assignment_statement (variable_list (identifier) @_a)))
      (return_statement (expression_list (identifier) @_b @injection.content))))
    (#eq? @_a @_b)
    (#set! injection.language "vim"))
]])
local eq_parser = ts.get_parser(eq_buf, 'lua')
eq_parser:parse(true)
local eq_has_vim = eq_parser:children()['vim'] ~= nil
ts.query.set('lua', 'injections', nil)

-- Rapid GC-stop edit + async parse + redraw stress loop
local gc_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(gc_buf)
api.nvim_buf_set_lines(gc_buf, 0, -1, false, {{
  'local M = {{}}',
  'function M.f(a, b)',
  '  local total = (a or 0) + (b or 1) -- comment_0',
  '  return string.format("val_%d_%s", total, "ok")',
  'end',
}})
ts.start(gc_buf, 'lua')
local gc_parser = ts.get_parser(gc_buf, 'lua')
gc_parser:parse(true)
collectgarbage('collect')
collectgarbage('stop')
for k = 1, 25 do
  local line = api.nvim_buf_get_lines(gc_buf, 2, 3, false)[1]
  api.nvim_buf_set_text(gc_buf, 2, #line, 2, #line, {{ string.char(97 + (k % 26)) }})
  gc_parser:parse({{ 0, 40 }}, function() end)
  vim.cmd('redraw!')
  fn.screenattr(3, 1)
end
collectgarbage('restart')
collectgarbage('collect')
local gc_stress_ok = gc_parser:trees()[1] ~= nil and not gc_parser:trees()[1]:root():has_error()

local out = {{
  lua_children = lua_children,
  lua_caps = lua_caps,
  lua_attrs = lua_attrs,
  lua_children_edited = lua_children_edited,
  lua_attrs_edited = lua_attrs_edited,
  lua_children_undone = lua_children_undone,
  lua_attrs_undone = lua_attrs_undone,
  md_children = md_children,
  md_caps = md_caps,
  c_children = c_children,
  cust_children = cust_children,
  custom_pred_hit = custom_pred_hits > 0,
  iter_matches_wrapped = im_wrap_calls > 0,
  ed_has_vim = ed_has_vim,
  eq_has_vim = eq_has_vim,
  gc_stress_ok = gc_stress_ok,
  rvim_lua_used_rust_inj = rvim_lua_used_rust_inj,
  rvim_md_used_rust_inj = rvim_md_used_rust_inj,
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
        timeout=30,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    parser_rtp = find_parser_rtp()
    with tempfile.TemporaryDirectory(prefix="ts-rust-inj-match-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", parser_rtp, tmp, "rvim", True)
        assert got["rvim_lua_used_rust_inj"] is True, "rvim did not use Rust injection plan for lua!"
        assert got["rvim_md_used_rust_inj"] is True, "rvim did not use Rust injection plan for markdown!"
        assert got["custom_pred_hit"] is True, "custom injection predicate fallback did not run!"
        assert got["iter_matches_wrapped"] is True, "Query.iter_matches monkey-patch fallback did not run!"
        assert got["ed_has_vim"] is True, "entire_document_range injection failed!"
        assert got["eq_has_vim"] is True, "cross-block #eq? @a @b failed!"
        assert got["gc_stress_ok"] is True, "GC-stop rapid edit stress failed!"

        if ORACLE.is_file():
            want = run_probe(ORACLE, None, None, tmp, "nvim", False)
            got_cmp = {k: v for k, v in got.items() if not k.startswith("rvim_")}
            want_cmp = {k: v for k, v in want.items() if not k.startswith("rvim_")}
            assert got_cmp == want_cmp, (
                f"ts_rust_injection_match parity mismatch:\ngot={json.dumps(got_cmp, indent=2)}\n"
                f"want={json.dumps(want_cmp, indent=2)}"
            )
            print("PASS ts_rust_injection_match_parity (exact match with nvim 0.12.6)")
        else:
            print("PASS ts_rust_injection_match_parity (oracle not installed; rvim invariants only)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
