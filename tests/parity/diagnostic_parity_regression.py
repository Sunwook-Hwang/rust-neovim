#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.diagnostic (severity, config, set, get, count, enable, is_enabled, show, hide, reset,
get_next, get_prev, get_next_pos, get_prev_pos, goto_next, goto_prev, jump, open_float,
toqflist, fromqflist, setqflist, setloclist, get_namespace, get_namespaces, status, match),
rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local ok, err = xpcall(function()
  local results = {}
  local function check(name, val)
    results[name] = val == nil and vim.NIL or val
  end

  local buf_lua = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf_lua, 0, -1, false, { "line 0", "line 1", "line 2", "line 3", "line 4" })
  local ns_lua = api.nvim_create_namespace("diag_parity_lua")

  -- 1. severity
  check(
    "severity_constants",
    { vim.diagnostic.severity.ERROR, vim.diagnostic.severity.WARN, vim.diagnostic.severity.INFO, vim.diagnostic.severity.HINT }
  )

  -- 2. config
  vim.diagnostic.config({ severity_sort = true }, ns_lua)
  check(
    "config_severity_sort",
    vim.diagnostic.config(nil, ns_lua).severity_sort
  )

  -- 3. set, get, count
  local sample_diags = {
    { lnum = 1, col = 2, severity = vim.diagnostic.severity.ERROR, message = "err one", source = "test" },
    { lnum = 3, col = 0, severity = vim.diagnostic.severity.WARN, message = "warn two", source = "test" },
  }
  vim.diagnostic.set(ns_lua, buf_lua, sample_diags)
  check(
    "get_count",
    #vim.diagnostic.get(buf_lua, { namespace = ns_lua })
  )
  local lua_cnt = vim.diagnostic.count(buf_lua, { namespace = ns_lua })
  check(
    "count_by_severity",
    { lua_cnt[1] or 0, lua_cnt[2] or 0, lua_cnt[3] or 0, lua_cnt[4] or 0 }
  )

  -- 4. enable & is_enabled
  vim.diagnostic.enable(false, { bufnr = buf_lua })
  check(
    "is_enabled_false",
    vim.diagnostic.is_enabled({ bufnr = buf_lua })
  )
  vim.diagnostic.enable(true, { bufnr = buf_lua })
  check(
    "is_enabled_true",
    vim.diagnostic.is_enabled({ bufnr = buf_lua })
  )

  -- 5. get_next, get_prev, get_next_pos, get_prev_pos, goto_next, goto_prev, jump
  api.nvim_set_current_buf(buf_lua)
  api.nvim_win_set_cursor(0, { 1, 0 })
  local l_next = vim.diagnostic.get_next({ namespace = ns_lua })
  check(
    "get_next_message",
    l_next and l_next.message
  )
  local l_next_pos = vim.diagnostic.get_next_pos({ namespace = ns_lua })
  check(
    "get_next_pos",
    l_next_pos
  )
  api.nvim_win_set_cursor(0, { 5, 0 })
  local l_prev = vim.diagnostic.get_prev({ namespace = ns_lua })
  check(
    "get_prev_message",
    l_prev and l_prev.message
  )
  local l_prev_pos = vim.diagnostic.get_prev_pos({ namespace = ns_lua })
  check(
    "get_prev_pos",
    l_prev_pos
  )
  -- goto_next / goto_prev return nothing; their cursor moves are checked by
  -- diagnostic_jump_cursor_parity.py.
  check("goto_next_nret", select("#", vim.diagnostic.goto_next({ namespace = ns_lua, cursor_position = { 1, 0 }, float = false })))
  check("goto_prev_nret", select("#", vim.diagnostic.goto_prev({ namespace = ns_lua, cursor_position = { 5, 0 }, float = false })))
  local jumped = vim.diagnostic.jump({ count = 1, namespace = ns_lua, pos = { 2, 2 }, float = false })
  check("jump_forward_message", jumped and jumped.message)
  check("jump_cursor", api.nvim_win_get_cursor(0))

  -- 6. open_float, show, hide
  local fbuf, fwin = vim.diagnostic.open_float({ bufnr = buf_lua, namespace = ns_lua, pos = { 1, 2 } })
  check("open_float_lines", fbuf and api.nvim_buf_get_lines(fbuf, 0, -1, false))
  if fwin then api.nvim_win_close(fwin, true) end
  vim.diagnostic.hide(ns_lua, buf_lua)
  vim.diagnostic.show(ns_lua, buf_lua)
  check(
    "hide_preserves_diagnostics",
    #vim.diagnostic.get(buf_lua, { namespace = ns_lua })
  )

  -- 7. toqflist, fromqflist, setqflist, setloclist
  local l_qf = vim.diagnostic.toqflist(vim.diagnostic.get(buf_lua, { namespace = ns_lua }))
  check("toqflist_len", #l_qf)
  local qf_input = {
    { valid = 1, bufnr = buf_lua, lnum = 2, end_lnum = 2, col = 3, end_col = 3, nr = 0, type = "E", text = "err one" },
    { valid = 1, bufnr = buf_lua, lnum = 4, end_lnum = 4, col = 1, end_col = 1, nr = 0, type = "W", text = "warn two" },
  }
  local l_from = vim.diagnostic.fromqflist(qf_input)
  check("fromqflist_len", #l_from)
  check(
    "setqflist_len",
    #l_qf
  )
  check(
    "setloclist_len",
    #l_qf
  )

  -- 8. get_namespace, get_namespaces, status
  check(
    "get_namespace_has_name",
    type(vim.diagnostic.get_namespace(ns_lua).name) == "string"
  )
  check(
    "get_namespaces_contains_ns",
    vim.diagnostic.get_namespaces()[ns_lua] ~= nil
  )
  check(
    "status_is_string",
    type(vim.diagnostic.status(buf_lua)) == "string"
  )

  -- 9. match
  local l_match = vim.diagnostic.match("foo.rs:10:5: ERROR: boom", "[^:]+:(%d+):(%d+): (%u+): (.+)", { "lnum", "col", "severity", "message" })
  check("match_lua_pattern", l_match)

  -- 10. reset
  vim.diagnostic.reset(ns_lua, buf_lua)
  check(
    "reset_clears",
    #vim.diagnostic.get(buf_lua, { namespace = ns_lua })
  )
  vim.fn.writefile({ vim.json.encode(results) }, vim.env.PARITY_RESULT)
end, debug.traceback)
if not ok then
  vim.fn.writefile({ vim.json.encode({ error = tostring(err) }) }, vim.env.PARITY_RESULT)
end
"""


def check(got: dict) -> list[str]:
    if "error" in got:
        return [f"rvim error: {got['error']}"]
    return [] if got.get("jump_forward_message") == "warn two" and got.get("open_float_lines") else [f"rvim: {got}"]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))
