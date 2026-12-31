#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.lsp runtime submodules with no client: log (levels, get/set_level, get_filename,
should_log), rpc (rpc_response_error, format_rpc_error, client_errors, create_read_loop
framing and errors), util.lookup_section, sync.compute_diff, status, health, omnifunc,
formatexpr, tagfunc, foldexpr, foldtext, foldclose, rvim vs official Neovim."""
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

  -- 1. log
  vim.lsp.log.set_level("WARN")
  check(
    "log_get_level",
    vim.lsp.log.get_level()
  )
  check(
    "log_get_filename_nonempty",
    type(vim.lsp.log.get_filename()) == "string" and #vim.lsp.log.get_filename() > 0
  )
  check(
    "log_levels_warn",
    vim.lsp.log.levels.WARN
  )

  for _, level in ipairs({2, 3, 4}) do
    check(
      "log_should_log_" .. level,
      vim.lsp.log.should_log(level)
    )
  end

  -- 2. rpc
  local l_err = vim.lsp.rpc.rpc_response_error(-32601, "missing")
  check("rpc_response_error", l_err)
  check(
    "rpc_format_error",
    vim.lsp.rpc.format_rpc_error(l_err)
  )
  check(
    "rpc_client_errors",
    vim.lsp.rpc.client_errors.READ_ERROR
  )

  local bodies, errors, exits = {}, {}, 0
  local reader = vim.lsp.rpc.create_read_loop(
    function(body) bodies[#bodies + 1] = body end,
    function() exits = exits + 1 end,
    function(_, kind) errors[#errors + 1] = kind end
  )
  reader(nil, "Content-Le")
  reader(nil, "ngth: 3\r\n\r\n한Content-Length: 2\r\n\r\n")
  reader(nil, "OK")
  reader("read failed")
  reader(nil, "Content-Length: bad\r\n\r\n")
  reader(nil, "Content-Length: 2\r\n\r\nno")
  reader()
  check("rpc_create_read_loop_frames_and_errors", {bodies, errors, exits})

  -- Configuration lookup
  local settings = {code = {word = 42, flag = false, [""] = "empty"}}
  for _, section in ipairs({"code.word", "code.flag", "code."}) do
    check(
      "util_lookup_section_" .. section,
      vim.lsp.util.lookup_section(settings, section)
    )
  end
  check(
    "util_lookup_section_missing",
    vim.lsp.util.lookup_section(settings, "code.missing") == vim.NIL
  )

  -- 3. sync.compute_diff
  local l_diff = require("vim.lsp.sync").compute_diff({ "hello world" }, { "hello rvim" }, 0, 1, 1, "utf-16", "\n")
  check("sync_compute_diff", l_diff)

  -- 4. status & health
  check(
    "status_idle_empty",
    vim.lsp.status()
  )
  check("health_check_fn", type(require("vim.lsp.health").check) == "function")

  -- 5. omnifunc, formatexpr, tagfunc, foldexpr, foldtext, foldclose
  check("omnifunc_findstart_no_client", vim.lsp.omnifunc(1, ""))
  check("formatexpr_no_client", vim.lsp.formatexpr())
  check(
    "tagfunc_no_client_empty",
    vim.lsp.tagfunc("foo", "", {})
  )
  check(
    "foldexpr_no_client",
    vim.lsp.foldexpr(1)
  )
  check(
    "foldtext_is_string",
    type(vim.lsp.foldtext()) == "string"
  )
  check("foldclose_no_client", { pcall(vim.lsp.foldclose, "imports", 0) })
  vim.fn.writefile({ vim.json.encode(results) }, vim.env.PARITY_RESULT)
end, debug.traceback)
if not ok then
  vim.fn.writefile({ vim.json.encode({ error = tostring(err) }) }, vim.env.PARITY_RESULT)
end
"""


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE,
                             check=lambda g: [f"rvim error: {g['error']}"] if "error" in g else []))
