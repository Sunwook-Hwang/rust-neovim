#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.net.request against a local HTTP server: 200 body callback, `outpath` file,
`outbuf` lines, 404 error reporting, returned handle `close`, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import http.server
import sys
import threading
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402


class _Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self) -> None:
        ok = self.path == "/hello"
        body = b"hello from local server\nline 2" if ok else b"not found"
        self.send_response(200 if ok else 404)
        self.send_header("Content-Type", "text/plain")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format: str, *args: object) -> None:
        pass


PROBE = r"""
local api = vim.api
local base = vim.env.NET_BASE
local outpath = vim.fn.tempname()
local ok_done, ok_err, ok_body = false, nil, nil
local buf = api.nvim_create_buf(false, true)
local handle = vim.net.request(base .. "/hello", { retry = 0, outbuf = buf }, function(err, res)
  ok_err, ok_body, ok_done = err, res and res.body or nil, true
end)
local file_done = false
vim.net.request(base .. "/hello", { retry = 0, outpath = outpath }, function() file_done = true end)
local err_done, err_msg, err_res = false, nil, nil
vim.net.request(base .. "/missing", { retry = 0 }, function(err, res)
  err_msg, err_res, err_done = err, res, true
end)
local waited = vim.wait(30000, function()
  return ok_done and file_done and err_done and #api.nvim_buf_get_lines(buf, 0, -1, false) == 2
end, 20)
vim.fn.writefile({ vim.json.encode({
  waited = waited,
  has_close = type(handle) == "table" and type(handle.close) == "function",
  ok_err_nil = ok_err == nil,
  ok_body = ok_body,
  buf_lines = api.nvim_buf_get_lines(buf, 0, -1, false),
  outpath_lines = vim.fn.filereadable(outpath) == 1 and vim.fn.readfile(outpath, "b") or vim.NIL,
  err_has_msg = type(err_msg) == "string" and #err_msg > 0,
  err_res_nil = err_res == nil,
}) }, vim.env.PARITY_RESULT)
"""


def main() -> int:
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), _Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        env = {"NET_BASE": f"http://127.0.0.1:{server.server_address[1]}"}
        return compare(Path(__file__).stem, PROBE, env=env,
                       check=lambda g: [] if g["waited"] and g["ok_body"] else [f"rvim requests failed: {g}"])
    finally:
        server.shutdown()
        server.server_close()


if __name__ == "__main__":
    raise SystemExit(main())
