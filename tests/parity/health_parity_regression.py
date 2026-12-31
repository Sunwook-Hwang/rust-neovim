#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.health start/info/ok/warn/error report lines and warn/error counters (multiline
indentation, :h/:help link rewriting, string and list advice), rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
-- Reads vim.health's s_output and check_summary upvalues (the report :checkhealth renders).
local function get_lua_health_state()
  local s_output, check_summary
  local i = 1
  while true do
    local name, val = debug.getupvalue(vim.health.warn, i)
    if not name then break end
    if name == 'check_summary' then
      check_summary = val
    end
    i = i + 1
  end
  local j = 1
  while true do
    local name, val = debug.getupvalue(vim.health.start, j)
    if not name then break end
    if name == 'collect_output' then
      local k = 1
      while true do
        local n2, v2 = debug.getupvalue(val, k)
        if not n2 then break end
        if n2 == 's_output' then
          s_output = v2
          break
        end
        k = k + 1
      end
    end
    j = j + 1
  end
  return s_output, check_summary
end

local function reset_lua_health()
  local s_output, check_summary = get_lua_health_state()
  for idx = #s_output, 1, -1 do s_output[idx] = nil end
  check_summary.warn = 0
  check_summary.error = 0
end

-- One report with every entry kind.
reset_lua_health()
vim.health.start('myplugin report')
vim.health.info('version 1.2.3\nsecond line\n  indented third')
vim.health.ok('config valid, see :h vim.health and :help checkhealth')
vim.health.warn('deprecated option', 'Use :h new-opt instead')
vim.health.warn('multi advice', { 'first tip\ncontinuation', 'second tip' })
vim.health.error('missing tool', { 'Install ripgrep', 'See :h rg-install' })
vim.health.error('plain error without advice')

local lua_lines, lua_summary = get_lua_health_state()

vim.fn.writefile({ vim.json.encode({ lines = lua_lines, summary = lua_summary }) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    return [] if got.get("lines") and got.get("summary") else [f"rvim produced no health report: {got}"]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
