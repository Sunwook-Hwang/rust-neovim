#!/usr/bin/env python3
"""Pinned nvim 0.12.6 regression test: Insert-mode 10k x 3 LSP publishDiagnostics must not split undo or drop DiagnosticChanged."""

import json
import os
from pathlib import Path
import select
import sys
import tempfile
import time

from _editor_env import editor_env
from _pty_process import PtyProcess

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

MOCK_LSP_PY = r"""
import json, sys, time

def send(obj):
    body = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(body)}\r\n\r\n".encode("ascii") + body)
    sys.stdout.buffer.flush()

def read_msg():
    cl = 0
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line == b"\r\n":
            break
        if line.lower().startswith(b"content-length:"):
            cl = int(line.split(b":", 1)[1].strip())
    return json.loads(sys.stdin.buffer.read(cl).decode("utf-8"))

while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": mid, "result": {"capabilities": {"executeCommandProvider": {"commands": ["p0.burst"]}}}})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": mid, "result": None})
    elif method == "exit":
        break
    elif method == "workspace/executeCommand":
        uri, rounds, count, gap = msg["params"]["arguments"]
        send({"jsonrpc": "2.0", "id": mid, "result": None})
        for r in range(1, rounds + 1):
            diags = [
                {
                    "range": {"start": {"line": i % 200, "character": 6}, "end": {"line": i % 200, "character": 12}},
                    "severity": (i % 4) + 1,
                    "source": "mock_lsp",
                    "code": f"W{i % 20}",
                    "message": f"burst r{r} diag #{i}",
                }
                for i in range(count)
            ]
            send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": uri, "diagnostics": diags}})
            if r < rounds:
                time.sleep(gap)
"""


def reply_tty(fd: int, data: bytes) -> None:
    if b"]11;?" in data:
        os.write(fd, b"\x1b]11;rgb:0000/0000/0000\x1b\\")
    if b"]10;?" in data:
        os.write(fd, b"\x1b]10;rgb:ffff/ffff/ffff\x1b\\")
    if b"\x1b[c" in data or b"\x1b[0c" in data:
        os.write(fd, b"\x1b[?62;22c")
    if b"[6n" in data:
        os.write(fd, b"\x1b[1;1R")


def drain(fd: int, secs: float) -> None:
    end = time.monotonic() + secs
    while time.monotonic() < end:
        r, _, _ = select.select([fd], [], [], 0.01)
        if r:
            try:
                d = os.read(fd, 65536)
            except OSError:
                break
            if not d:
                break
            reply_tty(fd, d)


def run_case(binary: Path, runtime: Path | None) -> dict:
    with tempfile.TemporaryDirectory(prefix="ws2-undo-reg-") as td:
        tdp = Path(td)
        lsp_py = tdp / "mock_lsp.py"
        lsp_py.write_text(MOCK_LSP_PY)
        buf_file = tdp / "sample.txt"
        buf_file.write_text("\n".join(f"local var_{i:04d} = {i} -- line_{i:04d}" for i in range(250)) + "\n")
        ready_file = tdp / "ready"
        state_file = tdp / "state.json"
        setup_lua = tdp / "setup.lua"
        setup_lua.write_text(
            f"""
local api = vim.api
vim.o.swapfile = false
vim.v.errmsg = ''
_G._orig_line1 = api.nvim_buf_get_lines(0, 0, 1, false)[1]
_G._diag_events = 0
api.nvim_create_autocmd('DiagnosticChanged', {{
  buffer = 0,
  callback = function()
    _G._diag_events = _G._diag_events + 1
  end,
}})
local cid = vim.lsp.start({{
  name = 'mock_ws2_undo',
  cmd = {{ {json.dumps(sys.executable)}, {json.dumps(str(lsp_py))} }},
  root_dir = {json.dumps(str(tdp))},
  on_attach = function(client, bufnr)
    _G._cid = client.id
    _G._bufnr = bufnr
    local f = assert(io.open({json.dumps(str(ready_file))}, 'w'))
    f:write('ready\\n')
    f:close()
  end,
}})
assert(cid, 'failed to start mock lsp')
function _G._trigger_burst()
  local c = vim.lsp.get_client_by_id(_G._cid)
  c:request('workspace/executeCommand', {{
    command = 'p0.burst',
    arguments = {{ vim.uri_from_bufnr(_G._bufnr), 3, 10000, 0.12 }},
  }}, function() end, _G._bufnr)
end
function _G._dump_state()
  local before = api.nvim_buf_get_lines(0, 0, 1, false)[1]
  vim.cmd('silent undo')
  local after = api.nvim_buf_get_lines(0, 0, 1, false)[1]
  local diags = vim.diagnostic.get(_G._bufnr)
  local f = assert(io.open({json.dumps(str(state_file))}, 'w'))
  f:write(vim.json.encode({{
    orig = _G._orig_line1,
    before = before,
    after = after,
    diag_events = _G._diag_events,
    final_diag_count = #diags,
    errmsg = vim.v.errmsg,
  }}))
  f:close()
end
"""
        )

        env = editor_env(binary, TERM="xterm-256color")
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        editor = PtyProcess([binary, "--clean", "-u", "NONE", "-i", "NONE", buf_file], env, size=(35, 110))
        master = editor.fd
        try:
            drain(master, 0.35)
            os.write(master, f"\x1b:luafile {setup_lua}\r".encode())
            t0 = time.monotonic()
            while not ready_file.exists() and time.monotonic() - t0 < 8.0:
                drain(master, 0.05)
            assert ready_file.exists(), f"{binary}: mock LSP failed to attach"

            os.write(master, b"\x1b:let &ul=&ul\r:lua _G._trigger_burst()\r1GA ")
            drain(master, 0.04)
            for ch in b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789abcd":
                os.write(master, bytes([ch]))
                drain(master, 0.025)
            drain(master, 1.0)
            os.write(master, b"\x1b:lua _G._dump_state()\r")
            t1 = time.monotonic()
            while not state_file.exists() and time.monotonic() - t1 < 8.0:
                drain(master, 0.05)
            os.write(master, b"\x1b:qa!\r")
            drain(master, 0.2)
        finally:
            editor.close()

        assert state_file.exists(), f"{binary}: state.json not written"
        return json.loads(state_file.read_text())


def main() -> int:
    if len(sys.argv) < 2:
        print(f"usage: {sys.argv[0]} <rvi-binary>", file=sys.stderr)
        return 2
    rvi = Path(sys.argv[1]).resolve()
    assert ORACLE.exists(), f"missing pinned nvim 0.12.6 at {ORACLE}"
    want = run_case(ORACLE, None)
    got = run_case(rvi, ROOT / "runtime")
    assert got == want, f"WS2 Insert undo/DiagnosticChanged parity mismatch:\ngot={json.dumps(got, indent=2)}\nwant={json.dumps(want, indent=2)}"
    assert got["after"] == got["orig"], f"undo did not restore orig: {got}"
    assert got["diag_events"] == 3, f"expected 3 DiagnosticChanged events, got {got}"
    assert got["final_diag_count"] == 10000, f"expected 10000 diagnostics, got {got}"
    assert got["errmsg"] == "", f"unexpected errmsg: {got['errmsg']}"
    print("PASS ws2_insert_publish_undo_parity (exact match with nvim 0.12.6: undo restored, diag_events=3, 0 errors)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
