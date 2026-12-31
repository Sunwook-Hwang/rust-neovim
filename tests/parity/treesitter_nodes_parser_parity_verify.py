#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.treesitter parser, LanguageTree, node text/range, is_ancestor, is_in_node_range,
node_contains, captures at pos/cursor, highlighter, foldexpr, inspect_tree, select,
rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local ts = vim.treesitter

ts.language.add("lua")

-- Seed a real Lua buffer for buffer-backed tests.
local buf = api.nvim_get_current_buf()
api.nvim_buf_set_lines(buf, 0, -1, false, {
  "local function add(a, b)",
  "  return a + b",
  "end",
})
api.nvim_set_option_value("filetype", "lua", { buf = buf })
api.nvim_win_set_cursor(0, { 1, 15 }) -- on `add`

local cases = {
  {
    name = "treesitter.get_string_parser_and_languagetree",
    lua = function()
      local p = ts.get_string_parser("local x = 42", "lua")
      local tree = p:parse()[1]
      local root = tree:root()
      local sr, sc, er, ec = ts.get_node_range(root)
      return { p:lang(), root:type(), sr, sc, er, ec }
    end,
  },
  {
    name = "treesitter.get_parser_and_get_node_text_range",
    lua = function()
      local p = ts.get_parser(0, "lua")
      local root = p:parse()[1]:root()
      local node = ts.get_node({ bufnr = 0, pos = { 0, 15 } })
      local sr, sc, er, ec = ts.get_node_range(node)
      local txt = ts.get_node_text(node, 0)
      local r6 = ts.get_range(node, 0)
      return { p:lang(), root:type(), node:type(), txt, sr, sc, er, ec, #r6 }
    end,
  },
  {
    name = "treesitter.is_ancestor_in_range_contains",
    lua = function()
      local p = ts.get_parser(0, "lua")
      local root = p:parse()[1]:root()
      local node = ts.get_node({ bufnr = 0, pos = { 0, 15 } })
      return {
        ts.is_ancestor(root, node),
        ts.is_ancestor(node, root),
        ts.is_in_node_range(node, 0, 16),
        ts.is_in_node_range(node, 1, 0),
        ts.node_contains(root, { 0, 15, 0, 18 }),
        ts.node_contains(node, { 0, 0, 2, 3 }),
      }
    end,
  },
  {
    name = "treesitter.captures_at_pos_and_cursor",
    -- Captures come from the buffer's active highlighter (nvim 0.12.6 returns {} without one).
    lua = function()
      local active = ts.highlighter.active[buf] ~= nil
      local caps = ts.get_captures_at_pos(0, 0, 15)
      local cur_caps = ts.get_captures_at_cursor(0)
      return { active, #caps >= 1, #cur_caps >= 1 }
    end,
  },
  {
    name = "treesitter.highlighter_foldexpr_inspect_select",
    -- inspect_tree returns nothing (nvim 0.12.6); the tree window is b:dev_inspect of the source.
    -- select("parent", 1) on `add` enters Visual mode over the identifier (cols 16..18).
    lua = function()
      local win = api.nvim_get_current_win()
      local hl = ts.highlighter.new(ts.get_parser(0, "lua"))
      local fe = ts.foldexpr(2)
      local nret = select("#", ts.inspect_tree({ bufnr = 0 }))
      local ft = vim.bo[api.nvim_win_get_buf(vim.b[buf].dev_inspect)].filetype
      api.nvim_set_current_win(win)
      api.nvim_win_set_cursor(0, { 1, 15 })
      ts.select("parent", 1)
      local sel = { api.nvim_get_mode().mode, vim.fn.getpos("v")[3], vim.fn.getpos(".")[3] }
      vim.cmd('execute "normal! \\<Esc>"')
      return { type(hl) == "table", type(fe) == "string", nret == 0, ft, sel }
    end,
  },
}
-- Each editor runs in its own temp cwd: report paths under it as <WORK>.
local work = vim.fn.getcwd()
local function norm(v)
  if type(v) == "string" then return (v:gsub(vim.pesc(work), "<WORK>")) end
  if type(v) == "table" then
    local t = {}
    for k, x in pairs(v) do t[k] = norm(x) end
    return t
  end
  return v
end
local out = {}
for _, c in ipairs(cases) do
  local ok, res = pcall(c.lua)
  out[c.name] = ok and norm(res) or { error = tostring(res) }
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    return [f"{k}: rvim error {v['error']}" for k, v in got.items() if isinstance(v, dict) and "error" in v]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
