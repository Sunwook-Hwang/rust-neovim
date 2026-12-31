#!/usr/bin/env python3
"""Everything a language server causes is handled in the order it arrives, as nvim 0.12.6.

A server sends small and large messages, whole or in pieces, then breaks its header, closes the
connection or exits. The callbacks, handlers, autocommands and the exit are noted in order.

Usage: lsp_event_order_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, pinned_nvim, same_directory

ROOT = Path(__file__).resolve().parents[1]
SERVER = r"""
import json, os, signal, socket, sys, time
if len(sys.argv) > 1:
    listener = socket.socket(socket.AF_UNIX)
    listener.bind(sys.argv[1] + ".new")
    listener.listen(1)
    os.rename(sys.argv[1] + ".new", sys.argv[1])
    stream = listener.accept()[0].makefile("rwb")
    source, sink = stream, stream
else:
    source, sink = sys.stdin.buffer, sys.stdout.buffer
waiting = b""
def flush():
    global waiting
    sink.write(waiting)
    sink.flush()
    waiting = b""
def frame(message, pad=0, wrong=0):
    body = json.dumps(message).encode()
    body = body[:-1] + b" " * pad + body[-1:]
    return b"Content-Length: %d\r\n\r\n" % (len(body) + wrong) + body
while True:
    size = 0
    while (line := source.readline()) != b"\r\n":
        if not line:
            sys.exit()
        size = int(line.split(b":")[1])
    message = json.loads(source.read(size))
    method, number = message["method"], message.get("id")
    if method == "initialize":
        waiting += frame({"jsonrpc": "2.0", "id": number, "result": {"capabilities": {}}})
        flush()
    elif method == "shutdown":
        waiting += frame({"jsonrpc": "2.0", "id": number, "result": None})
        flush()
    elif method == "exit":
        sys.exit()
    elif method == "test/run":
        # A client that stops the server while it sends still gets all of it.
        signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM})
        for step in message["params"]["steps"]:
            kind = step[0]
            if kind == "send":
                step[1].setdefault("jsonrpc", "2.0")
                if step[1].get("id") == "ID":
                    step[1]["id"] = number
                waiting += frame(step[1], *step[2:])
            elif kind == "raw":
                waiting += step[1].encode()
            elif kind == "pieces":
                everything, waiting = waiting, b""
                for at in range(0, len(everything), step[1]):
                    sink.write(everything[at:at + step[1]])
                    sink.flush()
                    time.sleep(0.004)
            elif kind == "stderr":
                sys.stderr.write("e" * step[1])
                sys.stderr.flush()
            elif kind == "exit":
                flush()
                os._exit(step[1])
            elif kind == "kill":
                flush()
                os.kill(os.getpid(), step[1])
        flush()
        signal.pthread_sigmask(signal.SIG_UNBLOCK, {signal.SIGTERM})
"""
CASES = r"""
vim.o.swapfile = false
local out = io.open('results', 'w')
out:setvbuf('line')
local python = vim.env.TEST_PYTHON
local BIG, HUGE = 40000, 300000
local uri = vim.uri_from_fname(vim.fn.getcwd() .. '/a.txt')
vim.cmd('edit a.txt')
vim.api.nvim_buf_set_lines(0, 0, -1, false, {'one', 'two', 'three'})
vim.cmd('new')
local trace, exits, clients = {}, {}, {}
local function note(client, what)
  trace[#trace + 1] = clients[client] .. ' ' .. what .. (vim.lsp.get_client_by_id(client) and ' known' or ' gone')
end
for _, event in ipairs({'LspDetach', 'LspNotify'}) do
  vim.api.nvim_create_autocmd(event, {callback = function(args) note(args.data.client_id, event) end})
end
vim.api.nvim_create_autocmd('DiagnosticChanged', {callback = function(args)
  trace[#trace + 1] = 'DiagnosticChanged ' .. #args.data.diagnostics
end})

-- An error message holds the editor for a second: note it only. File names in it differ.
vim.api.nvim_echo = function(chunks)
  local said = ''
  for _, chunk in ipairs(chunks) do said = said .. chunk[1] end
  trace[#trace + 1] = 'says ' .. said:gsub('"[^"]*rpc.lua:%d+: ', '"'):gsub(' Check log.*', ''):sub(1, 200)
end

local function start(name, connect)
  local cmd = {python, '-IS', 'server.py'}
  if connect then
    vim.system({python, '-IS', 'server.py', name})
    vim.wait(20000, function() return vim.uv.fs_stat(name) ~= nil end, 5)
    cmd = vim.lsp.rpc.connect(name)
  end
  local id = vim.lsp.start({
    name = name, cmd = cmd,
    -- Runs outside the main loop, so its place among the scheduled callbacks is not fixed in nvim either.
    on_exit = function(code, signal, client) exits[#exits + 1] = ('%s %d %d %s'):format(clients[client], code, signal, vim.in_fast_event()) end,
    on_error = function(code, err)
      trace[#trace + 1] = name .. ' on_error ' .. code .. ' ' .. (type(err) == 'string' and err:gsub('^.*rpc.lua:%d+: ', '') or type(err))
    end,
    handlers = {
      ['test/note'] = function(_, params, ctx) note(ctx.client_id, 'note ' .. params.text) end,
      ['test/stop'] = function(_, _, ctx) note(ctx.client_id, 'stop') vim.lsp.get_client_by_id(ctx.client_id):stop(true) end,
      ['test/ask'] = function(_, params, ctx) note(ctx.client_id, 'ask ' .. params.text) return {} end,
    },
  }, {bufnr = vim.fn.bufnr('a.txt')})
  clients[id] = name
  local client = vim.lsp.get_client_by_id(id)
  assert(vim.wait(20000, function() return client.initialized end, 5), name)
  return client
end
local function text(value, pad) return {'send', {method = 'test/note', params = {text = value}}, pad or 0} end
local function ask(value, pad) return {'send', {method = 'test/ask', id = 'q' .. value, params = {text = value}}, pad or 0} end
local function stop(pad) return {'send', {method = 'test/stop', params = {}}, pad or 0} end
local function reply(pad, fields) return {'send', vim.tbl_extend('force', {id = 'ID', result = {1}}, fields or {}), pad or 0} end
local function publish(count, pad)
  local list = vim.empty_dict() and {}
  for i = 1, count do
    list[i] = {range = {start = {line = i % 3, character = 0}, ['end'] = {line = i % 3, character = 2}}, message = 'm' .. i}
  end
  return {'send', {method = 'textDocument/publishDiagnostics', params = {uri = uri, diagnostics = list}}, pad or 0}
end

local ends = {
  exit = {{'exit', 0}}, code = {{'exit', 3}}, kill = {{'kill', 9}}, term = {{'kill', 15}},
  header = {{'raw', 'Nothing: 1\r\n\r\n'}}, stop = {stop()}, stopbig = {stop(BIG), text('after', BIG)},
  length = {{'send', {method = 'test/note', params = {text = 'long'}}, BIG, 7}, {'raw', 'Nothing: 1\r\n\r\n'}},
  stderr = {{'stderr', 3000}, {'exit', 0}},
}
local middles = {
  small = {reply(), text('a')},
  big = {reply(BIG), text('a')},
  huge = {reply(HUGE), text('a')},
  after = {text('a'), reply(BIG)},
  bigs = {text('a', BIG), reply(BIG), text('b'), text('c', BIG), text('d')},
  error = {reply(BIG, {result = vim.NIL, error = {code = -32000, message = 'no'}}), text('a')},
  publish = {publish(2, BIG), text('a'), publish(1)},
  mixed = {reply(BIG), publish(3, BIG), text('a'), publish(1, BIG), reply(0, {id = 999}), text('b')},
  broken = {{'raw', 'Content-Length: ' .. BIG .. '\r\n\r\n' .. ('x'):rep(BIG)}, text('a')},
  odd = {{'send', {id = vim.NIL, result = 1}, BIG}, {'send', {nothing = 1}, BIG}, text('a')},
  ask = {ask('x', BIG), ask('y'), reply()},
  pieces = {reply(BIG), text('a'), publish(1, BIG), {'pieces', 9000}},
}
local function settle(count)
  assert(vim.wait(20000, function() return #exits == count and #vim.lsp.get_clients() == 0 end, 5), vim.inspect({trace, exits}))
  vim.wait(20)
end
local function finish(case)
  out:write(vim.json.encode({case, trace, exits}), '\n')
  trace, exits = {}, {}
end
local number = 0
local function run(client, middle, last)
  client:request('test/run', {steps = vim.list_extend(vim.deepcopy(middles[middle]), ends[last])}, function(err, result, ctx)
    note(ctx.client_id, 'reply ' .. vim.inspect(err and err.message) .. ' ' .. vim.inspect(result, {newline = '', indent = ''}))
  end, vim.fn.bufnr('a.txt'))
end
for _, middle in ipairs(vim.fn.sort(vim.tbl_keys(middles))) do
  for _, last in ipairs(vim.fn.sort(vim.tbl_keys(ends))) do
    -- A closed socket loses what is on its way.
    local unread = vim.fn.has('linux') == 1 and middle == 'ask'
    for _, connect in ipairs((last == 'stopbig' or unread) and {false} or {false, true}) do
      number = number + 1
      run(start('s' .. number, connect), middle, last)
      settle(1)
      finish(('%s %s %s'):format(middle, last, connect and 'socket' or 'stdio'))
    end
  end
end

-- Several clients: the events of each one keep their order.
local many = {'huge', 'bigs', 'mixed', 'small', 'publish', 'pieces'}
local started = {}
for i, middle in ipairs(many) do started[i] = start('many' .. i, i % 2 == 0) end
for i, middle in ipairs(many) do run(started[i], middle, 'exit') end
settle(#many)
table.sort(exits)
local all = trace
for i in ipairs(many) do
  trace = vim.tbl_filter(function(line) return vim.startswith(line, 'many' .. i .. ' ') end, all)
  out:write(vim.json.encode({'several ' .. many[i], trace, exits}), '\n')
end

-- When the server left the answer to `ask` unread, Linux often says ECONNRESET, after which the client never ends.
for _, last in ipairs(vim.fn.has('linux') == 1 and vim.fn.sort(vim.tbl_keys(ends)) or {}) do
  if last ~= 'stopbig' then
    trace, exits, number = {}, {}, number + 1
    run(start('s' .. number, true), 'ask', last)
    vim.wait(20000, function() return #exits == 1 or table.concat(trace):find('on_error 4 ECONNRESET', 1, true) end, 5)
    vim.wait(20)
    finish(('ask %s unread'):format(last))
  end
end
out:close()
vim.cmd('qa!')
"""


def run(binary: Path) -> list:
    with same_directory() as home:
        (home / "cases.lua").write_text(CASES, encoding="utf-8")
        (home / "server.py").write_text(SERVER, encoding="utf-8")
        command = [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-c", "luafile cases.lua", "-c", "cquit"]
        done = subprocess.run(command, cwd=home, env=editor_env(binary, home, TEST_PYTHON=sys.executable),
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=300)
        results = home / "results"
        assert done.returncode == 0 and results.exists(), (binary, done.returncode, done.stderr[-900:])
        return [json.loads(line) for line in results.read_text(encoding="utf-8").splitlines()]


def without_reset(case: list) -> list:
    """The case as it is when the end of the connection comes as such and not as ECONNRESET."""
    name, trace, exits = case
    at = next((at for at, line in enumerate(trace) if line.endswith('Error READ_ERROR: "ECONNRESET"')), None)
    if not name.endswith(" unread") or at is None or not trace[at + 1].endswith(" on_error 4 ECONNRESET"):
        return case
    client = trace[at + 1].split()[0]
    return [name, [*trace[:at], f"{client} LspDetach known", "DiagnosticChanged 0"], [f"{client} 0 0 true"]]


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    want, got = run(Path(pinned_nvim())), run(rvi)
    assert len(want) == len(got) > 200, (len(want), len(got))
    want, got = ([without_reset(case) for case in side] for side in (want, got))
    bad = [(w[0], g[1:], w[1:]) for g, w in zip(got, want) if g != w]
    for case, mine, theirs in bad[:8]:
        print(f"{case}\n  rvim {mine}\n  nvim {theirs}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} cases differ from nvim")
    if sys.platform == "linux":
        print("lsp_event_order_parity: 8 servers on a socket end with an unread answer: that Linux says ECONNRESET then is left out")
    print(f"PASS: {len(want)} cases equal nvim")


if __name__ == "__main__":
    main()
