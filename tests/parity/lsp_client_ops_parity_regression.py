#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.lsp client/buffer/log APIs with no client attached: client_errors, client_is_stopped,
config/enable/is_enabled, buf_get_clients, get_active_clients, get_buffers_by_client_id,
for_each_buffer_client, buf_notify, buf_request, buf_request_sync, get_log_path,
set_log_level, stop_client, start_client, with, rvim vs official Neovim."""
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

  local bufnr = api.nvim_get_current_buf()

  -- 1. client_errors
  check(
    "client_errors_values",
    {
      vim.lsp.client_errors.INVALID_SERVER_MESSAGE,
      vim.lsp.client_errors.READ_ERROR,
      vim.lsp.client_errors[7],
    }
  )

  -- 2. client_is_stopped & client dispatcher
  check(
    "client_is_stopped_unknown",
    vim.lsp.client_is_stopped(999999)
  )
  check(
    "client_dispatcher_is_stopped",
    vim.lsp.client_is_stopped(999999)
  )

  -- 3. is_enabled
  vim.lsp.config("ops_parity", { cmd = { "true" }, filetypes = { "rust" } })
  check(
    "is_enabled_false_initially",
    vim.lsp.is_enabled("ops_parity")
  )
  vim.lsp.enable("ops_parity", true)
  check("is_enabled_true_after_enable", vim.lsp.is_enabled("ops_parity"))
  vim.lsp.enable("ops_parity", false)
  check("is_enabled_false_after_disable", vim.lsp.is_enabled("ops_parity"))

  -- 4. buf_get_clients, get_active_clients, get_buffers_by_client_id, for_each_buffer_client
  check(
    "buf_get_clients_empty",
    vim.lsp.buf_get_clients(bufnr)
  )
  check(
    "get_active_clients_empty",
    vim.lsp.get_active_clients()
  )
  check(
    "get_buffers_by_client_id_missing",
    vim.lsp.get_buffers_by_client_id(999999)
  )
  local lua_seen = 0
  vim.lsp.for_each_buffer_client(bufnr, function() lua_seen = lua_seen + 1 end)
  check("for_each_buffer_client_empty", lua_seen)

  -- 5. buf_notify, buf_request, buf_request_sync
  check(
    "buf_notify_no_clients",
    vim.lsp.buf_notify(bufnr, "textDocument/didSave", {})
  )
  local l_ids, l_cancel = vim.lsp.buf_request(bufnr, "textDocument/hover", {})
  check(
    "buf_request_no_clients_cancel_fn",
    { vim.tbl_count(l_ids), type(l_cancel) == "function" }
  )
  check(
    "buf_request_sync_no_clients",
    vim.lsp.buf_request_sync(bufnr, "textDocument/hover", {}, 100) == nil
  )

  -- 6. get_log_path & set_log_level
  check(
    "get_log_path_nonempty",
    type(vim.lsp.get_log_path()) == "string" and #vim.lsp.get_log_path() > 0
  )
  vim.lsp.set_log_level("WARN")
  check("log_level_after_set", vim.lsp.log.get_level())

  -- 7. stop_client & start_client
  check("stop_client_noop_ok", pcall(vim.lsp.stop_client, { 999999 }, true))
  check(
    "start_client_callable",
    type(vim.lsp.start_client) == "function"
  )

  -- 8. with
  local l_wrapped = vim.lsp.with(function(e, r, c, cfg) return { e, r, c, cfg.border } end, { border = "rounded" })
  check("with_binds_config", l_wrapped(1, 2, 3))
  vim.fn.writefile({ vim.json.encode(results) }, vim.env.PARITY_RESULT)
end, debug.traceback)
if not ok then
  vim.fn.writefile({ vim.json.encode({ error = tostring(err) }) }, vim.env.PARITY_RESULT)
end
"""


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE,
                             check=lambda g: [f"rvim error: {g['error']}"] if "error" in g else []))
