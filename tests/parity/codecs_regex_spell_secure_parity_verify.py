#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.base64, vim.mpack, vim.regex (match_str, match_line, E769 on "["), vim.spell.check
and vim.secure trust/read, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local sample_file = vim.fn.getcwd() .. "/sample.lua"
vim.fn.writefile({ "return 42" }, sample_file)
local cases = {
  base64 = function()
    local e1 = vim.base64.encode("Hello, rvim!")
    local e2 = vim.base64.encode("")
    return { e1, vim.base64.decode(e1), e2, vim.base64.decode(e2) }
  end,
  mpack = function()
    return vim.mpack.decode(vim.mpack.encode({ 1, -2, true, false, "neovim", { a = 10, b = { 3, 4 } } }))
  end,
  regex = function()
    local re = vim.regex([[\v\d+]])
    local s1, e1 = re:match_str("abc123def")
    local s2 = re:match_str("abcdef")
    api.nvim_buf_set_lines(0, 0, -1, false, { "foo 987 bar" })
    local s3, e3 = re:match_line(0, 0)
    return { s1, e1, s2 == nil, s3, e3 }
  end,
  regex_e769 = function()
    local ok, err = pcall(vim.regex, "[")
    return { ok, tostring(err):find("E769", 1, true) ~= nil }
  end,
  spell = function()
    vim.bo.spelllang = ""
    return { vim.spell.check("hello world") == nil }
  end,
  secure = function()
    local ok1, p1 = vim.secure.trust({ action = "allow", path = sample_file })
    local content = vim.secure.read(sample_file)
    local ok2 = vim.secure.trust({ action = "deny", path = sample_file })
    local denied = vim.secure.read(sample_file)
    local ok3 = vim.secure.trust({ action = "remove", path = sample_file })
    return { ok1, p1 ~= nil, content, ok2, denied == nil, ok3 }
  end,
}
local out = {}
for name, fn in pairs(cases) do
  local ok, res = pcall(fn)
  out[name] = ok and res or { error = tostring(res) }
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    bad = [f"{k}: rvim error {v['error']}" for k, v in got.items() if isinstance(v, dict) and "error" in v]
    if got.get("secure", [None, None, None])[2] != "return 42\n":
        bad.append(f"secure.read: {got.get('secure')}")
    return bad


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
