#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""BUG-PA-001: vim.lsp.buf.type_definition / declaration / hover against a mock server that
returns empty locations (and lacks declaration/hover): the vim.notify messages and levels,
rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

MOCK_SERVER = r"""#!/usr/bin/env python3
import json, sys

def send(msg):
    body = json.dumps(msg).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(body)}\r\n\r\n".encode("ascii") + body)
    sys.stdout.buffer.flush()

while True:
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            sys.exit(0)
        if line in (b"\r\n", b"\n"):
            break
        k, _, v = line.decode("ascii", "replace").partition(":")
        headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    if n <= 0:
        continue
    msg = json.loads(sys.stdin.buffer.read(n).decode("utf-8"))
    method = msg.get("method")
    if method == "initialize":
        send({
            "jsonrpc": "2.0",
            "id": msg["id"],
            "result": {
                "capabilities": {
                    "textDocumentSync": 1,
                    "definitionProvider": True,
                    "typeDefinitionProvider": True,
                }
            },
        })
    elif method in ("textDocument/typeDefinition", "textDocument/definition"):
        send({"jsonrpc": "2.0", "id": msg["id"], "result": []})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        sys.exit(0)
"""

PROBE = r"""
local notes = {}
vim.notify = function(msg, level) table.insert(notes, { msg = msg, level = level }) end
local root = vim.env.LSP_ROOT
vim.cmd("edit " .. vim.fn.fnameescape(root .. "/sample.lua"))
local cid = vim.lsp.start({ name = "mock", cmd = { vim.env.LSP_PY, root .. "/mock_lsp.py" }, root_dir = root })
local function wait(n) return vim.wait(30000, function() return #notes >= n end, 5) end
local inited = vim.wait(30000, function()
  local c = vim.lsp.get_client_by_id(cid)
  return c ~= nil and c.initialized
end, 5)
vim.lsp.buf.type_definition()
wait(1)
vim.lsp.buf.declaration()
wait(2)
vim.lsp.buf.hover()
wait(3)
vim.lsp.stop_client(cid, true)
vim.fn.writefile({ vim.json.encode({ inited = inited, notes = notes }) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    n = got["notes"]
    ok = (got["inited"] and len(n) == 3 and n[0] == {"msg": "No locations found", "level": 2}
          and n[1]["level"] == 3 and "textDocument/declaration" in n[1]["msg"]
          and n[2]["level"] == 4 and "textDocument/hover" in n[2]["msg"])
    return [] if ok else [f"rvim notifications: {got}"]


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="rvi-lsp-noloc-") as td:
        tmp = Path(td).resolve()
        (tmp / "mock_lsp.py").write_text(MOCK_SERVER, encoding="utf-8")
        (tmp / "sample.lua").write_text("local x = 1\nreturn x\n", encoding="utf-8")
        env = {"LSP_ROOT": str(tmp), "LSP_PY": sys.executable}
        return compare(Path(__file__).stem, PROBE, env=env, check=check)


if __name__ == "__main__":
    raise SystemExit(main())
