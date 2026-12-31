#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.lsp.buf against a mock server: definition/declaration/implementation/type_definition
and document_symbol `on_list`, hover float, rename; the default hover handler; the default
LSP keymaps (K, grr, grn, gri, grt, gra, gO) once a client attaches, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

MOCK_SERVER = r'''
import json, sys

def read_msg():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        k, v = line.decode("ascii").split(":", 1)
        headers[k.strip().lower()] = v.strip()
    length = int(headers["content-length"])
    body = sys.stdin.buffer.read(length)
    return json.loads(body.decode("utf-8"))

def send_msg(obj):
    raw = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii") + raw)
    sys.stdout.buffer.flush()

while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    req_id = msg.get("id")
    params = msg.get("params") or {}
    if method == "initialize":
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "capabilities": {
                    "hoverProvider": True,
                    "definitionProvider": True,
                    "declarationProvider": True,
                    "implementationProvider": True,
                    "typeDefinitionProvider": True,
                    "referencesProvider": True,
                    "renameProvider": True,
                    "documentSymbolProvider": True,
                }
            },
        })
    elif method == "textDocument/hover":
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {"contents": {"kind": "markdown", "value": "hover docs line"}},
        })
    elif method in (
        "textDocument/definition",
        "textDocument/declaration",
        "textDocument/implementation",
        "textDocument/typeDefinition",
    ):
        uri = params["textDocument"]["uri"]
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": [
                {"uri": uri, "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}}},
            ],
        })
    elif method == "textDocument/references":
        send_msg({"jsonrpc": "2.0", "id": req_id, "result": []})
    elif method == "textDocument/rename":
        uri = params["textDocument"]["uri"]
        new_name = params["newName"]
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "changes": {
                    uri: [
                        {
                            "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}},
                            "newText": new_name,
                        }
                    ]
                }
            },
        })
    elif method == "textDocument/documentSymbol":
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": [
                {
                    "name": "foo",
                    "kind": 12,
                    "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}},
                    "selectionRange": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}},
                }
            ],
        })
    elif method == "shutdown":
        send_msg({"jsonrpc": "2.0", "id": req_id, "result": None})
    elif method == "exit":
        break
'''

PROBE = r"""
local api = vim.api
local r = {}
local ok, err = xpcall(function()
  local root = vim.env.LSP_ROOT
  r.default_hover_handler_is_fn = type(vim.lsp.handlers["textDocument/hover"]) == "function"
  vim.cmd("edit " .. vim.fn.fnameescape(root .. "/sample.lua"))
  local buf = api.nvim_get_current_buf()
  local attached = false
  api.nvim_create_autocmd("LspAttach", { buffer = buf, once = true, callback = function() attached = true end })
  local id = vim.lsp.start({ name = "buf_ops", cmd = { vim.env.LSP_PY, root .. "/mock_lsp.py" }, root_dir = root },
    { bufnr = buf })
  r.attached = vim.wait(30000, function() return attached end, 20)
  -- Default LSP maps: K is buffer-local on attach, gr* and gO are global defaults.
  local function has(lhs, local_only)
    local m = vim.fn.maparg(lhs, "n", false, true)
    return not vim.tbl_isempty(m) and (not local_only or m.buffer == 1)
  end
  r.default_keymaps = { has("K", true), has("grr"), has("grn"), has("gri"), has("grt"), has("gra"), has("gO") }
  local counts = {}
  for _, fn in ipairs({ "definition", "declaration", "implementation", "type_definition" }) do
    local n = -1
    vim.lsp.buf[fn]({ on_list = function(l) n = #l.items end })
    vim.wait(30000, function() return n >= 0 end, 20)
    counts[fn] = n
  end
  r.on_list_counts = counts
  local sym = nil
  vim.lsp.buf.document_symbol({ on_list = function(l) sym = l.items[1] and l.items[1].text end })
  vim.wait(30000, function() return sym ~= nil end, 20)
  r.document_symbol_text = sym
  local wins_before = #api.nvim_list_wins()
  vim.lsp.buf.hover()
  r.hover_opens_float = vim.wait(30000, function() return #api.nvim_list_wins() > wins_before end, 20)
  vim.lsp.buf.rename("bar")
  vim.wait(30000, function() return api.nvim_buf_get_lines(buf, 0, 1, false)[1] == "bar = 1" end, 20)
  r.renamed = api.nvim_buf_get_lines(buf, 0, 1, false)[1]
  vim.lsp.stop_client(id, true)
end, debug.traceback)
if not ok then r = { error = tostring(err) } end
vim.fn.writefile({ vim.json.encode(r) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    if "error" in got:
        return [f"rvim error: {got['error']}"]
    ok = got["attached"] and got["renamed"] == "bar = 1" and got["hover_opens_float"] and all(got["default_keymaps"])
    return [] if ok else [f"rvim: {got}"]


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="lsp-buf-ops-") as td:
        root = Path(td).resolve()
        (root / "mock_lsp.py").write_text(MOCK_SERVER, encoding="utf-8")
        (root / "sample.lua").write_text("foo = 1\n", encoding="utf-8")
        env = {"LSP_ROOT": str(root), "LSP_PY": sys.executable}
        return compare(Path(__file__).stem, PROBE, env=env, check=check)


if __name__ == "__main__":
    raise SystemExit(main())
