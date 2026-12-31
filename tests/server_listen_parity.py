#!/usr/bin/env python3
"""serverstart(), serverstop(), serverlist() and sockconnect() answer as nvim's do.

Names, paths and TCP addresses, a port that the system picks, an address that is taken, a file that a dead
server left behind, a directory that is missing, a name that is too long, a client in both directions, and a
server that is stopped while a client is connected.

Usage: server_listen_parity.py <candidate> [case ...]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]

PRELUDE = r"""
local dir = vim.env.SERVER_TEST_DIR
local own = vim.v.servername
local function shown(value)
  local text = type(value) == 'string' and value or (vim.inspect(value):gsub('%s+', ' '))
  text = text:gsub(vim.pesc(own), '<own>'):gsub(vim.pesc(dir), '<dir>')
  text = text:gsub(vim.pesc(vim.fn.stdpath('run')), '<run>')
  text = text:gsub('/(%w+)%.' .. vim.fn.getpid() .. '%.%d+', '/%1.<pid>'):gsub('/r?n?vim%.<pid>', '/<app>.<pid>')
  return (text:gsub('(127%.0%.0%.1):%d%d%d%d+', '%1:<port>'):gsub('(localhost):%d%d%d%d+', '%1:<port>'))
end
local function out(...)
  local parts = {}
  for i = 1, select('#', ...) do parts[i] = shown((select(i, ...))) end
  io.write(table.concat(parts, ' ; ') .. '\n')
end
local function try(f, ...)
  local ok, result = pcall(f, ...)
  return ok, ok and result or (tostring(result):gsub('^.-(E%d+:)', '%1'))
end
local function start(...) out('start', try(vim.fn.serverstart, ...)) end
local function list() out('list', vim.fn.serverlist(), vim.v.servername) end
"""

CASES = {
    "names": r"""
list()
start('one'); start(dir .. '/two'); start(); start('')
list()
out(vim.fn.serverstop(dir .. '/two'), vim.fn.serverstop(dir .. '/two'), vim.fn.serverstop(''))
list()
""",
    "primary": r"""
start(dir .. '/a'); start(dir .. '/b')
out(vim.fn.serverstop(own)); list()
out(vim.fn.serverstop(vim.v.servername)); list()
out(vim.fn.serverstop(vim.v.servername)); list()
start(dir .. '/c'); list()
""",
    "taken": r"""
start(dir .. '/a'); start(dir .. '/a'); list()
out(vim.fn.serverstop(dir .. '/a')); start(dir .. '/a'); list()
""",
    "stale file": r"""
vim.fn.writefile({ 'left' }, dir .. '/stale')
start(dir .. '/stale'); list()
out(vim.uv.fs_stat(dir .. '/stale').type)
""",
    "no directory": r"""
start(dir .. '/missing/a'); start(dir .. '/missing/')
vim.fn.mkdir(dir .. '/closed', '', tonumber('500', 8))
start(dir .. '/closed/a'); list()
""",
    "too long": r"""
start(dir .. '/' .. ('x'):rep(150)); start(dir .. '/' .. ('y'):rep(400)); list()
""",
    "tcp": r"""
start('127.0.0.1:0'); start('127.0.0.1:'); start('localhost:0'); list()
start('127.0.0.1:65536'); start('127.0.0.1:x'); start('127.0.0.1:-1'); start(':0'); start('256.1.1.1:0')
local all = vim.fn.serverlist()
start(all[2]); list()
out(vim.fn.serverstop(all[2])); start(all[2]); out(#vim.fn.serverlist())
""",
    "clients": r"""
for _, address in ipairs({ dir .. '/a', '127.0.0.1:0' }) do
  local at = vim.fn.serverstart(address)
  local answer, closed = '', false
  local function served()
    return #vim.tbl_filter(function(c) return c.stream == 'socket' end, vim.api.nvim_list_chans())
  end
  local function ask(client, text)
    answer = ''
    client:write(vim.mpack.encode({ 0, 1, 'nvim_eval', { text } }))
    vim.wait(4000, function() return answer ~= '' or closed end, 5)
    out(closed or vim.mpack.decode(answer), served())
  end
  local function connect()
    local client = address:find('/') and vim.uv.new_pipe() or vim.uv.new_tcp()
    local status
    local function done(err) status = err or 'connected' end
    if address:find('/') then client:connect(at, done)
    else client:connect('127.0.0.1', tonumber(at:match('%d+$')), done) end
    vim.wait(4000, function() return status end, 5)
    out(status)
    client:read_start(function(_, data) if data then answer = answer .. data else closed = true end end)
    return client
  end
  local first, second = connect(), connect()
  ask(first, '6*7'); ask(second, '"two"')
  out(vim.fn.serverstop(at))
  ask(first, '1+1')
  connect():close()
  first:close(); second:close()
  vim.wait(2000, function() return served() == 0 end, 5)
  out(served(), #vim.fn.serverlist())
end
""",
    "connect errors": r"""
out(try(vim.fn.sockconnect, 'pipe', dir .. '/none', {}))
out(try(vim.fn.sockconnect, 'tcp', '127.0.0.1:1', {}))
out(try(vim.fn.sockconnect, 'tcp', '127.0.0.1', {}))
out(try(vim.fn.sockconnect, 'tcp', '127.0.0.1:nosuchport', {}))
""",
}


def run(editor: Path, code: str, candidate: bool) -> tuple[int, str, str]:
    with tempfile.TemporaryDirectory(prefix="srv", dir="/tmp") as home:
        env = editor_env(editor, Path(home), SERVER_TEST_DIR=home)
        if candidate:
            env["VIMRUNTIME"] = str(ROOT / "runtime")
        done = subprocess.run(
            [str(editor), "--headless", "--clean", "-i", "NONE", "-u", "NONE", "-l", "-"],
            input=PRELUDE + code,
            capture_output=True,
            text=True,
            timeout=60,
            env=env,
            cwd=home,
        )
        subprocess.run(["chmod", "-R", "u+w", home], check=False)
        return done.returncode, done.stdout.strip(), done.stderr.replace(home, "<dir>").strip()


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    candidate, nvim = Path(sys.argv[1]).resolve(), pinned_nvim()
    wanted = sys.argv[2:] or list(CASES)
    failures = []
    for name in wanted:
        want = run(nvim, CASES[name], False)
        got = run(candidate, CASES[name], True)
        if got != want:
            failures.append(f"{name}:\n    nvim {want}\n    rvim {got}")
    if failures:
        print("FAIL server_listen_parity:")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    print(f"PASS server_listen_parity ({len(wanted)} cases)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
