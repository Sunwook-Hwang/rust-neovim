#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.lsp core with no server: get_clients, get_client_by_id, buf_is_attached, buf_attach_client,
buf_request_all, config/enable/get_configs, util (make_position_params, make_formatting_params,
make_range_params, character_offset, trim_empty_lines, locations_to_items, apply_text_edits),
diagnostic.get_namespace, protocol constants and make_client_capabilities, handlers,
semantic_tokens.is_enabled, on a UTF-8 Rust buffer, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
vim.cmd("edit " .. vim.fn.fnameescape(vim.env.LSP_SAMPLE))
local bufnr = api.nvim_get_current_buf()
api.nvim_win_set_cursor(0, {2, 4})
local sample_uri = vim.uri_from_bufnr(bufnr)

local results = {}
local ok, err = xpcall(function()
local function check(name, val)
  results[name] = val == nil and vim.NIL or val
end

-- 1. lsp/get-clients & lsp/get-client-by-id & lsp/buf-is-attached?
check(
  "get_clients_empty",
  vim.lsp.get_clients()
)
check(
  "get_client_by_id_missing",
  vim.lsp.get_client_by_id(999999) == nil
)
check(
  "buf_is_attached_false",
  vim.lsp.buf_is_attached(bufnr, 999999)
)
check(
  "buf_attach_missing_client_false",
  vim.lsp.buf_attach_client(bufnr, 999999)
)
vim.lsp.buf_detach_client(bufnr, 999999)
check(
  "buf_request_all_no_clients_cancel_fn",
  type(vim.lsp.buf_request_all(bufnr, "textDocument/hover", {}, function() end)) == "function"
)

-- 2. lsp/config, lsp/enable, lsp/get-configs
vim.lsp.config("parity_dummy", { cmd = { "true" }, filetypes = { "rust" } })
check(
  "get_configs_count_positive",
  #vim.lsp.get_configs({ filetype = "rust" }) >= 1
)
check("enable_ok", pcall(vim.lsp.enable, "parity_dummy", true))
check("enabled_after_enable", vim.lsp.is_enabled("parity_dummy"))
check("disable_ok", pcall(vim.lsp.enable, "parity_dummy", false))

-- 3. lsp/util
check(
  "util_make_position_params",
  vim.lsp.util.make_position_params(0, "utf-16")
)
check(
  "util_make_formatting_params",
  vim.lsp.util.make_formatting_params({ tabSize = 4, insertSpaces = true })
)
check(
  "util_make_range_params",
  vim.lsp.util.make_range_params(0, "utf-16")
)
check(
  "util_character_offset_utf16",
  vim.lsp.util.character_offset(bufnr, 1, 16, "utf-16")
)
check(
  "util_trim_empty_lines",
  vim.lsp.util.trim_empty_lines({ "", "", "a", "", "b", "" })
)

local locs = {
  {
    uri = sample_uri,
    range = {
      start = { line = 1, character = 4 },
      ["end"] = { line = 1, character = 7 },
    },
  },
}
local lua_items = vim.lsp.util.locations_to_items(locs, "utf-16")
check("util_locations_to_items", lua_items)

-- apply_text_edits on a scratch buffer
local b_lua = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(b_lua, 0, -1, false, { "hello world" })
vim.lsp.util.apply_text_edits({
  {
    range = { start = { line = 0, character = 6 }, ["end"] = { line = 0, character = 11 } },
    newText = "rvim",
  },
}, b_lua, "utf-16")
check(
  "util_apply_text_edits",
  api.nvim_buf_get_lines(b_lua, 0, -1, false)
)

-- 4. lsp/diagnostic
check(
  "diagnostic_get_namespace_positive",
  type(vim.lsp.diagnostic.get_namespace(1)) == "number" and vim.lsp.diagnostic.get_namespace(1) > 0
)

-- 5. lsp/protocol
check(
  "protocol_error_codes_parse_error",
  vim.lsp.protocol.ErrorCodes.ParseError
)
check(
  "protocol_symbol_kind_function",
  { vim.lsp.protocol.SymbolKind.Function, vim.lsp.protocol.SymbolKind[12] }
)
check(
  "protocol_completion_item_kind_method",
  { vim.lsp.protocol.CompletionItemKind.Method, vim.lsp.protocol.CompletionItemKind[2] }
)
check(
  "protocol_diagnostic_severity",
  { vim.lsp.protocol.DiagnosticSeverity.Error, vim.lsp.protocol.DiagnosticSeverity[2] }
)
check(
  "protocol_text_document_sync_kind",
  { vim.lsp.protocol.TextDocumentSyncKind.Incremental, vim.lsp.protocol.TextDocumentSyncKind[1] }
)
check(
  "protocol_make_client_capabilities_has_textDocument",
  type(vim.lsp.protocol.make_client_capabilities().textDocument) == "table"
)

-- 6. lsp/handlers
check(
  "handlers_known_is_function",
  type(vim.lsp.handlers["textDocument/publishDiagnostics"]) == "function"
)
check(
  "handlers_unknown_is_absent",
  vim.lsp.handlers["textDocument/nonexistent_parity_method"] == nil
)

-- 7. lsp/semantic-tokens
check(
  "semantic_tokens_is_enabled_bool",
  vim.lsp.semantic_tokens.is_enabled({ bufnr = bufnr })
)

end, debug.traceback)
if not ok then results = { error = tostring(err) } end
vim.fn.writefile({ vim.json.encode(results) }, vim.env.PARITY_RESULT)
"""


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="lsp-parity-") as td:
        sample = Path(td).resolve() / "sample.rs"
        sample.write_text("fn main() {\n    let x = \"한글\";\n}\n", encoding="utf-8")
        return compare(Path(__file__).stem, PROBE, env={"LSP_SAMPLE": str(sample)},
                       check=lambda g: [f"rvim error: {g['error']}"] if "error" in g else [])


if __name__ == "__main__":
    raise SystemExit(main())
