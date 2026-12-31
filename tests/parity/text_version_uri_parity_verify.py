#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.text (diff, hexencode, hexdecode, indent), vim.version (parse, cmp, eq, gt, ge, lt,
le, range, intersect, last) and vim.uri_* (encode, decode, from/to fname and bufnr),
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
  -- vim.text (4)
  {
    name = "text.hexencode_hexdecode",
    lua = function()
      local enc = vim.text.hexencode("Hello, Neovim!")
      local dec, err1 = vim.text.hexdecode(enc)
      local bad1, err2 = vim.text.hexdecode("ABC")
      local bad2, err3 = vim.text.hexdecode("ZZZZ")
      return { enc, dec, err1 == nil, bad1 == nil, err2, bad2 == nil, err3 }
    end,
  },
  {
    name = "text.indent",
    lua = function()
      local s1, o1 = vim.text.indent(0, "  a\n    b\n")
      local s2, o2 = vim.text.indent(4, "  a\n    b")
      local s3, o3 = vim.text.indent(2, "\ta\n\t\tb", { expandtab = 4 })
      return { s1, o1, s2, o2, s3, o3 }
    end,
  },
  {
    name = "text.diff",
    lua = function()
      return vim.text.diff("a\nb\n", "a\nc\n", { result_type = "indices" })
    end,
  },

  -- vim.version (10)
  {
    name = "version.parse_and_cmp",
    lua = function()
      local v1 = vim.version.parse("1.2.3-rc.10+build.4")
      local v2 = vim.version.parse("1.2.3-rc.2")
      local v3 = vim.version.parse("1.2", { strict = true })
      local v4 = vim.version.parse("v1.2", { strict = false })
      return {
        v1.major, v1.minor, v1.patch, v1.prerelease, v1.build,
        v3 == nil,
        v4.major, v4.minor, v4.patch,
        vim.version.cmp(v1, v2),
        vim.version.eq("1.2.3+a", "1.2.3+b"),
        vim.version.gt(v1, v2),
        vim.version.ge("1.2.3", "1.2.3"),
        vim.version.lt("1.2.3-alpha", "1.2.3"),
        vim.version.le("1.2.3", "1.2.4"),
      }
    end,
  },
  {
    name = "version.range_intersect_last",
    lua = function()
      local r1 = vim.version.range("1.0.0 - 2.0.0")
      local r2 = vim.version.range("^1.2.3")
      local r3 = vim.version.range("~1.2.3")
      local inter = vim.version.intersect(r1, r2)
      local none = vim.version.intersect(vim.version.range("<1.0.0"), vim.version.range(">=2.0.0"))
      local best = vim.version.last({ vim.version.parse("0.9.0"), vim.version.parse("1.10.0"), vim.version.parse("1.2.0") })
      return {
        r1:has("1.5.0"), r1:has("2.0.0"),
        r2:has("1.9.0"), r2:has("2.0.0"),
        r3:has("1.2.9"), r3:has("1.3.0"),
        inter ~= nil, inter.from.major, inter.from.minor, inter.from.patch,
        inter.to.major, inter.to.minor, inter.to.patch,
        none == nil,
        best.major, best.minor, best.patch,
      }
    end,
  },

  -- vim.uri (6)
  {
    name = "uri.encode_decode_fname_bufnr",
    lua = function()
      local enc = vim.uri_encode("/a/b c/d%e.txt")
      local dec = vim.uri_decode(enc)
      local u = vim.uri_from_fname("/var/empty/hello world.lua")
      local f = vim.uri_to_fname(u)
      local nf = vim.uri_to_fname("https://example.com/x")
      local b = vim.uri_to_bufnr(u)
      local u2 = vim.uri_from_bufnr(b)
      return { enc, dec, u, f, nf, b > 0, u2 == u }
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
