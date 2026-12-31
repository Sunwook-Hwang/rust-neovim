#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.tty.query: XTGETTCAP response parsing, hex decoding, terminfo escape normalisation,
boolean capabilities and the timeout fallback, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local hex = vim.text.hexencode
local function send_resp(cap, val)
  local seq = "\027P1+r" .. hex(cap) .. (val and ("=" .. hex(val)) or "")
  api.nvim_exec_autocmds("TermResponse", { data = { sequence = seq } })
end
local out
local ok, err = pcall(function()
  local results = {}
  require("vim.tty").query({ "setaf", "Tc", "missing_cap" }, function(cap, found, seq)
    results[cap] = { found = found, seq = seq == nil and "<nil>" or seq }
  end)
  send_resp("setaf", "\\E[38;5;%p1m")
  send_resp("Tc", nil)
  local done = vim.wait(30000, function() return results.missing_cap ~= nil end, 25)
  out = { results = results, timeout_fired = done }
end)
if not ok then out = { error = tostring(err) } end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    if "error" in got:
        return [f"rvim error: {got['error']}"]
    return [] if got.get("timeout_fired") and "setaf" in got["results"] else [f"rvim incomplete: {got}"]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
