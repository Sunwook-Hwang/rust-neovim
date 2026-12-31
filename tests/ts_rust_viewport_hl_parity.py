#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for WS1 native Rust viewport Treesitter highlighter."""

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


def run_probe(binary: Path, runtime: Path | None, parser_rtp: Path | None, tmp: Path, tag: str, is_rvim: bool) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    rtp_line = f"vim.opt.rtp:prepend({json.dumps(str(parser_rtp))})\n" if parser_rtp else ""
    script.write_text(
        f"""
{rtp_line}local api = vim.api
local fn = vim.fn
local ts = vim.treesitter
local hl_mod = require('vim.treesitter.highlighter')

vim.o.columns = 100
vim.o.lines = 40
vim.o.swapfile = false
vim.g._ts_force_sync_parsing = true

local function screen_row_attrs(row1, max_col)
  local attrs = {{}}
  for c = 1, max_col do
    local a = fn.screenattr(row1, c)
    local syn = fn.synIDattr(a, 'name')
    attrs[c] = {{ a > 0 and 1 or 0, syn }}
  end
  return attrs
end

local function inspect_captures(buf, positions)
  local out = {{}}
  for i, pos in ipairs(positions) do
    local info = vim.inspect_pos(buf, pos[1], pos[2])
    local caps = {{}}
    for _, item in ipairs(info.treesitter or {{}}) do
      caps[#caps + 1] = {{
        capture = item.capture,
        lang = item.lang,
        hl_group = item.hl_group,
        priority = item.metadata and item.metadata.priority or nil,
        conceal = item.metadata and item.metadata.conceal or nil,
      }}
    end
    table.sort(caps, function(a, b)
      if a.lang ~= b.lang then return a.lang < b.lang end
      return a.capture < b.capture
    end)
    out[i] = caps
  end
  return out
end

-- 1. Standard Lua highlighting + predicates (#eq?, #any-of?, #lua-match?) + post-edit redraw
local lua_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(lua_buf)
api.nvim_buf_set_lines(lua_buf, 0, -1, false, {{
  '--- Doc comment line',
  '--@param self table',
  '-- regular comment TODO',
  'local MAX_SIZE = 42',
  'local function greet(self, name)',
  '  local s = string.match("abc123", "%d+")',
  '  print(_VERSION, math.sin(1), coroutine.wrap, s)',
  '  return name',
  'end',
}})
ts.start(lua_buf, 'lua')
vim.cmd('redraw!')

local lua_hl = hl_mod.active[lua_buf]
local rvim_used_fast_plan = false
local rvim_cursors_closed_after_redraw = true
if {str(is_rvim).lower()} then
  local lq = lua_hl._queries['lua']
  rvim_used_fast_plan = (lq ~= nil and lq._rust_plan ~= nil and lq._rust_plan ~= false)
  for _, st in ipairs(lua_hl._highlight_states) do
    if st.rust_cursor ~= nil then
      rvim_cursors_closed_after_redraw = false
    end
  end
end

local lua_positions = {{
  {{ 0, 2 }},   -- doc comment
  {{ 1, 2 }},   -- --@param doc comment
  {{ 2, 4 }},   -- regular comment
  {{ 3, 0 }},   -- local keyword
  {{ 3, 6 }},   -- MAX_SIZE constant (#lua-match?)
  {{ 3, 17 }},  -- 42 number
  {{ 4, 15 }},  -- greet function
  {{ 4, 21 }},  -- self (#eq?)
  {{ 5, 19 }},  -- match (#any-of?)
  {{ 5, 36 }},  -- %d+ regexp
  {{ 6, 2 }},   -- print (#any-of? builtin)
  {{ 6, 8 }},   -- _VERSION (#eq?)
  {{ 6, 18 }},  -- math (#any-of? module.builtin)
  {{ 6, 31 }},  -- coroutine (#eq?)
  {{ 7, 2 }},   -- return
}}
local lua_before = inspect_captures(lua_buf, lua_positions)
local lua_attrs_before = {{
  screen_row_attrs(1, 20),
  screen_row_attrs(4, 20),
  screen_row_attrs(7, 45),
}}

-- Edit buffer and redraw
api.nvim_buf_set_lines(lua_buf, 3, 4, false, {{ 'local NEW_CONST = 999' }})
api.nvim_buf_set_text(lua_buf, 7, 9, 7, 13, {{ 'NEW_CONST' }})
vim.cmd('redraw!')
local lua_after = inspect_captures(lua_buf, {{
  {{ 3, 6 }},   -- NEW_CONST
  {{ 3, 18 }},  -- 999
  {{ 7, 9 }},   -- NEW_CONST in return
}})
local lua_attrs_after = {{
  screen_row_attrs(4, 22),
  screen_row_attrs(8, 20),
}}

-- 2. Markdown with injections (markdown + markdown_inline + lua fenced block) + conceal/offset
local md_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(md_buf)
api.nvim_buf_set_lines(md_buf, 0, -1, false, {{
  '# Heading Title',
  'Some *italic* and `code` text',
  '```lua',
  'local INJECTED_CONST = print("hi")',
  '```',
}})
ts.start(md_buf, 'markdown')
vim.cmd('redraw!')
local md_caps = inspect_captures(md_buf, {{
  {{ 0, 2 }},   -- heading
  {{ 1, 6 }},   -- italic
  {{ 1, 19 }},  -- code
  {{ 3, 0 }},   -- injected lua local
  {{ 3, 6 }},   -- injected lua INJECTED_CONST
  {{ 3, 23 }},  -- injected lua print
}})
local md_attrs = {{
  screen_row_attrs(1, 16),
  screen_row_attrs(4, 34),
}}

-- 3. Priority + spell + #offset! + conceal custom query
local cust_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(cust_buf)
api.nvim_buf_set_lines(cust_buf, 0, -1, false, {{
  'local PRIORITY_TEST = "hello"',
}})
ts.query.set('lua', 'highlights', [[
  "local" @keyword
  ((identifier) @constant
    (#lua-match? @constant "^[A-Z_]+$")
    (#set! priority 130))
  ((string) @string @spell
    (#offset! @string 0 1 0 -1)
    (#set! @string conceal "S"))
]])
ts.start(cust_buf, 'lua')
vim.cmd('redraw!')
local cust_caps = inspect_captures(cust_buf, {{
  {{ 0, 0 }},
  {{ 0, 6 }},
  {{ 0, 24 }},
}})

-- 4. Custom add_predicate and add_directive fallback
local pred_hits = 0
local dir_hits = 0
ts.query.add_predicate('ws1-is-special?', function(match, _, bufnr, pred)
  pred_hits = pred_hits + 1
  local nodes = match[pred[2]]
  if not nodes or #nodes == 0 then return false end
  return ts.get_node_text(nodes[1], bufnr) == 'SPECIAL_ID'
end, {{ force = true }})
ts.query.add_directive('ws1-tag!', function(_, _, _, _, metadata)
  dir_hits = dir_hits + 1
  metadata.priority = 140
end, {{ force = true }})

local pd_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(pd_buf)
api.nvim_buf_set_lines(pd_buf, 0, -1, false, {{
  'local SPECIAL_ID = normal_id',
}})
ts.query.set('lua', 'highlights', [[
  ((identifier) @constant
    (#ws1-is-special? @constant)
    (#ws1-tag!))
  (identifier) @variable
]])
ts.start(pd_buf, 'lua')
vim.cmd('redraw!')
local pd_caps = inspect_captures(pd_buf, {{
  {{ 0, 6 }},   -- SPECIAL_ID
  {{ 0, 19 }},  -- normal_id
}})

-- Restore default lua highlights query
ts.query.set('lua', 'highlights', nil)

-- 5. Monkey-patch fallback: nvim_buf_set_extmark
local mp_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(mp_buf)
api.nvim_buf_set_lines(mp_buf, 0, -1, false, {{
  'local MP_CONST = 1',
}})
ts.start(mp_buf, 'lua')
local orig_set_extmark = api.nvim_buf_set_extmark
local extmark_wrap_calls = 0
api.nvim_buf_set_extmark = function(...)
  extmark_wrap_calls = extmark_wrap_calls + 1
  return orig_set_extmark(...)
end
vim.cmd('redraw!')
api.nvim_buf_set_extmark = orig_set_extmark

-- 6. Monkey-patch fallback: Query.iter_captures
local mp_hl = hl_mod.active[mp_buf]
local q_obj = mp_hl:get_query('lua'):query()
local orig_iter = q_obj.iter_captures
local iter_wrap_calls = 0
q_obj.iter_captures = function(self_q, ...)
  iter_wrap_calls = iter_wrap_calls + 1
  return orig_iter(self_q, ...)
end
vim.cmd('redraw!')
q_obj.iter_captures = orig_iter

-- 7. C highlighting (#has-ancestor?, #not-has-parent?, #set! priority 95, #lua-match?)
local c_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(c_buf)
api.nvim_buf_set_lines(c_buf, 0, -1, false, {{
  '#define MAX_LEN 128',
  '/** doc comment */',
  'static int foo(int x) {{',
  '  return __builtin_expect(x, 1) + MAX_LEN;',
  '}}',
}})
ts.start(c_buf, 'c')
vim.cmd('redraw!')
local c_used_fast_plan = false
if {str(is_rvim).lower()} then
  local cq = hl_mod.active[c_buf]._queries['c']
  c_used_fast_plan = (cq ~= nil and cq._rust_plan ~= nil and cq._rust_plan ~= false)
end
local c_caps = inspect_captures(c_buf, {{
  {{ 0, 8 }},   -- MAX_LEN
  {{ 1, 3 }},   -- doc comment
  {{ 2, 11 }},  -- foo
  {{ 3, 9 }},   -- __builtin_expect
  {{ 3, 34 }},  -- MAX_LEN
}})
local c_attrs = {{
  screen_row_attrs(1, 19),
  screen_row_attrs(4, 42),
}}

-- 8. Fold skipping (tests cursor re-exec when range skips over a closed fold)
local fold_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(fold_buf)
local flines = {{ 'local TOP_CONST = 1' }}
for i = 1, 20 do
  flines[#flines + 1] = ('local mid_%d = %d'):format(i, i)
end
flines[#flines + 1] = 'local BOT_CONST = print(TOP_CONST)'
api.nvim_buf_set_lines(fold_buf, 0, -1, false, flines)
ts.start(fold_buf, 'lua')
vim.wo.foldmethod = 'manual'
vim.cmd('2,21fold')
vim.cmd('redraw!')
local fold_attrs = {{
  screen_row_attrs(1, 19),
  screen_row_attrs(3, 34),
}}

-- 9. Multiline C string with escape sequence: redraw! twice (cache hit on frame 2 must preserve inner @string.escape)
local c_ml_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(c_ml_buf)
api.nvim_buf_set_lines(c_ml_buf, 0, -1, false, {{
  [=[const char *s = "line1\\n\\]=],
  [=[line2\\n";]=],
}})
ts.start(c_ml_buf, 'c')
vim.cmd('redraw!')
local c_ml_attrs_f1 = {{
  screen_row_attrs(1, 25),
  screen_row_attrs(2, 9),
}}
vim.cmd('redraw!')
local c_ml_attrs_f2 = {{
  screen_row_attrs(1, 25),
  screen_row_attrs(2, 9),
}}

-- 10. Bug #15: >100KB node exceeding LUA_MATCH_STEP_LIMIT must fall back to Lua (never silent false)
api.nvim_set_hl(0, '@r38hit', {{ fg = '#ff00ff' }})
api.nvim_set_hl(0, '@r38miss', {{ fg = '#00ffff' }})
local big_pat_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(big_pat_buf)
vim.wo.wrap = false
api.nvim_buf_set_lines(big_pat_buf, 0, -1, false, {{
  '-- ' .. string.rep('a', 110000) .. 'NEEDLE',
  '-- no_match_here',
}})
ts.query.set('lua', 'highlights', [[
  ((comment) @r38hit (#lua-match? @r38hit "NEEDLE"))
  ((comment) @r38miss (#not-lua-match? @r38miss "NEEDLE"))
]])
ts.start(big_pat_buf, 'lua')
vim.cmd('redraw!')
local big_pat_attrs = {{
  screen_row_attrs(1, 5),
  screen_row_attrs(2, 5),
}}

-- 11. LuaJIT %g/%G graphic character class in Rust #lua-match? fast path
local gclass_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(gclass_buf)
api.nvim_buf_set_lines(gclass_buf, 0, -1, false, {{
  'local abc = 1 -- has space',
}})
ts.query.set('lua', 'highlights', [[
  ((identifier) @r38hit (#lua-match? @r38hit "^%g+$"))
  ((comment) @r38miss (#lua-match? @r38miss "%G"))
]])
ts.start(gclass_buf, 'lua')
vim.cmd('redraw!')
local gclass_attrs = {{
  screen_row_attrs(1, 26),
}}
ts.query.set('lua', 'highlights', nil)

local out = {{
  lua_before = lua_before,
  lua_attrs_before = lua_attrs_before,
  lua_after = lua_after,
  lua_attrs_after = lua_attrs_after,
  md_caps = md_caps,
  md_attrs = md_attrs,
  cust_caps = cust_caps,
  pd_caps = pd_caps,
  c_caps = c_caps,
  c_attrs = c_attrs,
  fold_attrs = fold_attrs,
  c_ml_attrs_f1 = c_ml_attrs_f1,
  c_ml_attrs_f2 = c_ml_attrs_f2,
  big_pat_attrs = big_pat_attrs,
  gclass_attrs = gclass_attrs,
  pred_hit = pred_hits > 0,
  dir_hit = dir_hits > 0,
  extmark_wrapped = extmark_wrap_calls > 0,
  iter_wrapped = iter_wrap_calls > 0,
  rvim_used_fast_plan = rvim_used_fast_plan,
  rvim_c_used_fast_plan = c_used_fast_plan,
  rvim_cursors_closed_after_redraw = rvim_cursors_closed_after_redraw,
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
    with tempfile.TemporaryDirectory(prefix="ts-rust-viewport-hl-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", parser_rtp, tmp, "rvim", True)
        assert got["rvim_used_fast_plan"] is True, "rvim did not use Rust fast plan for lua!"
        assert got["rvim_c_used_fast_plan"] is True, "rvim did not use Rust fast plan for c!"
        assert got["rvim_cursors_closed_after_redraw"] is True, "rvim left Rust cursor open after redraw!"
        assert got["pred_hit"] is True and got["dir_hit"] is True, got
        assert got["extmark_wrapped"] is True, "nvim_buf_set_extmark monkey-patch fallback did not trigger!"
        assert got["iter_wrapped"] is True, "Query.iter_captures monkey-patch fallback did not trigger!"

        if ORACLE.is_file():
            want = run_probe(ORACLE, None, None, tmp, "nvim", False)
            # Compare all parity fields (exclude rvim-only diagnostic flags)
            got_cmp = {k: v for k, v in got.items() if not k.startswith("rvim_")}
            want_cmp = {k: v for k, v in want.items() if not k.startswith("rvim_")}
            assert got_cmp == want_cmp, (
                f"ts_rust_viewport_hl parity mismatch:\ngot={json.dumps(got_cmp, indent=2)}\n"
                f"want={json.dumps(want_cmp, indent=2)}"
            )
            print("PASS ts_rust_viewport_hl_parity (exact match with nvim 0.12.6)")
        else:
            print("PASS ts_rust_viewport_hl_parity (oracle not installed; rvim invariants only)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
