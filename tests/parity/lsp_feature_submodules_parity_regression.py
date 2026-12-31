#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.lsp feature submodules with no client: codelens, inlay_hint, document_color,
inline_completion (enable/is_enabled/get), linked_editing_range and on_type_formatting
enable, rvim vs official Neovim."""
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

  -- 1. codelens
  check(
    "codelens_default_disabled",
    vim.lsp.codelens.is_enabled({ bufnr = bufnr })
  )
  vim.lsp.codelens.enable(true, { bufnr = bufnr })
  check(
    "codelens_enabled_after_enable",
    vim.lsp.codelens.is_enabled({ bufnr = bufnr })
  )
  check(
    "codelens_get_empty",
    vim.lsp.codelens.get({ bufnr = bufnr })
  )

  -- 2. inlay_hint
  check(
    "inlay_hint_default_disabled",
    vim.lsp.inlay_hint.is_enabled({ bufnr = bufnr })
  )
  vim.lsp.inlay_hint.enable(true, { bufnr = bufnr })
  check(
    "inlay_hint_enabled_after_enable",
    vim.lsp.inlay_hint.is_enabled({ bufnr = bufnr })
  )
  check(
    "inlay_hint_get_empty",
    vim.lsp.inlay_hint.get({ bufnr = bufnr })
  )

  -- 3. document_color
  check(
    "document_color_default_enabled",
    vim.lsp.document_color.is_enabled({ bufnr = bufnr })
  )
  vim.lsp.document_color.enable(false, { bufnr = bufnr })
  check(
    "document_color_disabled_after_toggle",
    vim.lsp.document_color.is_enabled({ bufnr = bufnr })
  )

  -- 4. inline_completion
  check(
    "inline_completion_default_disabled",
    vim.lsp.inline_completion.is_enabled({ bufnr = bufnr })
  )
  vim.lsp.inline_completion.enable(true, { bufnr = bufnr })
  check(
    "inline_completion_enabled_after_enable",
    vim.lsp.inline_completion.is_enabled({ bufnr = bufnr })
  )
  check(
    "inline_completion_get_empty",
    vim.lsp.inline_completion.get({ bufnr = bufnr }) == false
  )

  -- 5. linked_editing_range
  vim.lsp.linked_editing_range.enable(true, { bufnr = bufnr })
  check(
    "linked_editing_range_enable_ok",
    true
  )

  -- 6. on_type_formatting
  vim.lsp.on_type_formatting.enable(true, { bufnr = bufnr })
  check(
    "on_type_formatting_enable_ok",
    true
  )
  vim.fn.writefile({ vim.json.encode(results) }, vim.env.PARITY_RESULT)
end, debug.traceback)
if not ok then
  vim.fn.writefile({ vim.json.encode({ error = tostring(err) }) }, vim.env.PARITY_RESULT)
end
"""


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE,
                             check=lambda g: [f"rvim error: {g['error']}"] if "error" in g else []))
