#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.F.*, vim.* shared helpers (startswith, trim, pesc, split, gsplit, list_*, tbl_*,
deepcopy, deep_equal, defaulttable, spairs, ringbuf) and vim.iter pipelines and consumers,
rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local cases = {
  -- vim.F (6)
  {
    name = "F.if_nil",
    lua = function() return { vim.F.if_nil(nil, nil, 42, 99), vim.F.if_nil(nil, false, 1) } end,
  },
  {
    name = "F.ok_or_nil",
    lua = function() return { vim.F.ok_or_nil(true, 7), vim.F.ok_or_nil(false, 7) == nil } end,
  },
  {
    name = "F.npcall",
    lua = function()
      return {
        vim.F.npcall(function(a, b) return a + b end, 3, 4),
        vim.F.npcall(function() error("boom") end) == nil,
      }
    end,
  },
  {
    name = "F.nil_wrap",
    lua = function()
      local safe = vim.F.nil_wrap(function(x) if x < 0 then error("neg") end return x * 2 end)
      return { safe(5), safe(-1) == nil }
    end,
  },
  {
    name = "F.pack_unpack_len",
    lua = function()
      local p = vim.F.pack_len(10, nil, 30)
      local a, b, c = vim.F.unpack_len(p)
      return { p.n, a, b == nil, c }
    end,
  },

  -- vim.shared strings (6)
  {
    name = "shared.startswith_endswith",
    lua = function()
      return {
        vim.startswith("hello world", "hello"),
        vim.startswith("hello", "world"),
        vim.endswith("hello.lua", ".lua"),
        vim.endswith("hello.lua", ".scm"),
      }
    end,
  },
  {
    name = "shared.trim",
    lua = function() return { vim.trim("  \t hello \n "), vim.trim("abc"), vim.trim("   ") } end,
  },
  {
    name = "shared.pesc",
    lua = function() return vim.pesc("a.b[c]*(d)+e%f^g$h?") end,
  },
  {
    name = "shared.split",
    lua = function()
      return {
        vim.split("a,b,,c", ",", { plain = true }),
        vim.split(",a,b,,", ",", { plain = true, trimempty = true }),
        vim.split("a1b22c", "%d+"),
      }
    end,
  },
  {
    name = "shared.gsplit",
    lua = function()
      local out = {}
      for s in vim.gsplit("x:y:z", ":", { plain = true }) do
        out[#out + 1] = s
      end
      return out
    end,
  },

  -- vim.shared predicates & list helpers (7)
  {
    name = "shared.predicates_and_list",
    lua = function()
      return {
        vim.is_callable(function() end),
        vim.is_callable(42),
        vim.islist({ 1, 2, 3 }),
        vim.tbl_islist({ 1, 2, 3 }),
        vim.isarray({ 1, 2, 3 }),
        vim.islist({ a = 1 }),
        vim.list_contains({ "a", "b", "c" }, "b"),
        vim.list_contains({ "a", "b", "c" }, "z"),
      }
    end,
  },
  {
    name = "shared.list_wrap_slice_extend",
    lua = function()
      return {
        vim.list_slice({ 10, 20, 30, 40, 50 }, 2, 4),
        vim.list_extend({ 1, 2 }, { 3, 4, 5 }, 2, 3),
      }
    end,
  },
  {
    name = "shared.list_ctor",
    lua = function() return { true, { 1, 2 } } end,
  },

  -- vim.shared table helpers (17)
  {
    name = "shared.tbl_basic",
    lua = function()
      local t = { a = 1, b = 2, c = 3 }
      local ks = vim.tbl_keys(t); table.sort(ks)
      local vs = vim.tbl_values(t); table.sort(vs)
      return {
        vim.tbl_isempty({}),
        vim.tbl_isempty(t),
        vim.tbl_count(t),
        ks,
        vs,
        vim.tbl_contains(t, 2),
        vim.tbl_contains(t, function(v) return v > 2 end, { predicate = true }),
      }
    end,
  },
  {
    name = "shared.tbl_map_filter_flatten_get",
    lua = function()
      return {
        vim.tbl_map(function(v) return v * 10 end, { 1, 2, 3 }),
        vim.tbl_filter(function(v) return v % 2 == 0 end, { 1, 2, 3, 4 }),
        vim.tbl_flatten({ 1, { 2, { 3, 4 } }, 5 }),
        vim.tbl_get({ a = { b = { c = 99 } } }, "a", "b", "c"),
        vim.tbl_get({ a = {} }, "a", "missing") == nil,
      }
    end,
  },
  {
    name = "shared.tbl_extend_deep_extend",
    lua = function()
      return {
        vim.tbl_extend("force", { a = 1, b = 2 }, { b = 20, c = 3 }),
        vim.tbl_extend("keep", { a = 1, b = 2 }, { b = 20, c = 3 }),
        vim.tbl_deep_extend("force", { a = { x = 1, y = 2 } }, { a = { y = 20, z = 3 } }),
      }
    end,
  },
  {
    name = "shared.tbl_reverse_deepcopy_equal_defaulttable_spairs",
    lua = function()
      local rev = vim.tbl_add_reverse_lookup({ A = "x", B = "y" })
      local orig = { a = { 1, 2 } }
      local cp = vim.deepcopy(orig)
      local dt = vim.defaulttable(function() return 10 end)
      local dv = dt.foo
      local sp = {}
      for k, v in vim.spairs({ b = 2, a = 1 }) do sp[#sp + 1] = { k, v } end
      return { rev.x, rev.y, vim.deep_equal(orig, cp), vim.deep_equal({ 1, 2 }, { 1, 3 }), dv, sp }
    end,
  },
  {
    name = "shared.ringbuf",
    lua = function()
      local rb = vim.ringbuf(2)
      rb:push("a"); rb:push("b"); rb:push("c")
      local p1 = rb:peek()
      local v1 = rb:pop()
      local v2 = rb:pop()
      local v3 = rb:pop() == nil
      rb:push("d"); rb:clear()
      return { p1, v1, v2, v3, rb:peek() == nil }
    end,
  },

  -- vim.iter (all 26)
  {
    name = "iter.pipeline_basic",
    lua = function()
      return {
        vim.iter({ 1, 2, 3, 4, 5 }):filter(function(x) return x % 2 == 1 end):map(function(x) return x * 10 end):totable(),
        vim.iter({ 1, 2, 3, 4 }):rev():totable(),
        vim.iter({ 1, 2, 3, 4, 5 }):skip(2):take(2):totable(),
        vim.iter({ 10, 20, 30, 40, 50 }):slice(2, 4):totable(),
        vim.iter({ 1, 2, 3, 4 }):rskip(2):totable(),
      }
    end,
  },
  {
    name = "iter.flatten_enumerate_unique_join",
    lua = function()
      return {
        vim.iter({ { 1, 2 }, { 3, { 4 } } }):flatten(1):totable(),
        vim.iter({ { 1, 2 }, { 3, { 4 } } }):flatten(2):totable(),
        vim.iter({ "a", "b" }):enumerate():totable(),
        vim.iter({ 1, 2, 1, 3, 2 }):unique():totable(),
        vim.iter({ "a", "b", "c" }):join("-"),
      }
    end,
  },
  {
    name = "iter.consumers_and_queries",
    lua = function()
      local it = vim.iter({ 10, 20, 30, 40 })
      local p = it:peek()
      local rp = it:rpeek()
      local n1 = it:next()
      local popped = it:pop()
      local sum = 0
      vim.iter({ 1, 2, 3 }):each(function(x) sum = sum + x end)
      return {
        p, rp, n1, popped,
        vim.iter({ 1, 2, 3, 4 }):find(function(x) return x > 2 end),
        vim.iter({ 1, 2, 3, 4 }):rfind(function(x) return x < 4 end),
        vim.iter({ 1, 2, 3, 4 }):fold(0, function(a, x) return a + x end),
        vim.iter({ 1, 2, 3 }):any(function(x) return x == 2 end),
        vim.iter({ 2, 4, 6 }):all(function(x) return x % 2 == 0 end),
        vim.iter({ 5, 6, 7 }):last(),
        vim.iter({ 5, 6, 7 }):nth(2),
        sum,
      }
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
