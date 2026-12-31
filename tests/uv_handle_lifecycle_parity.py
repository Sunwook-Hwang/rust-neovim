"""The life of vim.uv handles and requests is that of nvim 0.12.6.

Timers, pipes, TCP and UDP on localhost, processes, file watchers, async handles, workers and
requests are used, closed twice, closed and collected inside their own callbacks, with a nested
turn of the loop there, and left open at the end of the editor. The order of the callbacks, the
values they get and the error texts are compared.

Usage: uv_handle_lifecycle_parity.py [rvi-binary]
"""

from __future__ import annotations

import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PRELUDE = r"""
local uv, out = vim.uv, assert(io.open(vim.env.PARITY_OUT, 'w'))
out:setvbuf('no')
local function text(v)
  if type(v) == 'userdata' or type(v) == 'function' then return type(v) end
  if type(v) == 'table' then return (vim.inspect(v, { newline = '', indent = '' })) end
  return tostring(v)
end
local function log(...)
  local t = {}
  for i = 1, select('#', ...) do t[i] = text((select(i, ...))) end
  out:write((table.concat(t, ' '):gsub('0x%x+', 'PTR'):gsub('\n.*', '')), '\n')
end
local function try(what, f, ...) log(what, pcall(f, ...)) end
local function wait(f) log('done in time', (vim.wait(20000, f, 2)), 'line ' .. debug.getinfo(2, 'l').currentline) end
local function finish()
  log('last line')
  vim.cmd('qa!')
end
local function main()
"""
MAIN = r"""
local simple = {
  timer = function(f) local h = uv.new_timer() h:start(0, 0, function() f(h) end) return h end,
  idle = function(f) local h = uv.new_idle() h:start(function() f(h) end) return h end,
  check = function(f) local h = uv.new_check() h:start(function() f(h) end) return h end,
  prepare = function(f) local h = uv.new_prepare() h:start(function() f(h) end) return h end,
  async = function(f) local h h = uv.new_async(function() f(h) end) h:send() return h end,
}
for _, name in ipairs({ 'timer', 'idle', 'check', 'prepare', 'async' }) do
  local make = simple[name]
  local n, closed = 0, 0
  local h
  h = make(function(me)
    n = n + 1
    if me:is_closing() then return end
    log(name, 'runs', me == h, me:is_active(), me:get_type())
    me:close(function() closed = closed + 1 log(name, 'closed', me:is_closing(), me:is_active()) end)
    try(name .. ' closed twice', me.close, me)
    try(name .. ' closed twice, with a callback', me.close, me, function() log('never') end)
    collectgarbage()
    log(name, 'nested', uv.run('nowait'))
    collectgarbage()
    log(name, 'after the nested turn', closed)
  end)
  log(name, h, h:has_ref(), h:unref(), h:has_ref(), h:ref(), h:has_ref())
  wait(function() return closed == 1 end)
  log(name, 'calls', n >= 1)
  try(name .. ' after the end', h.is_active, h)
  try(name .. ' closed after the end', h.close, h)
  try(name .. ' tostring', tostring, h)
end

-- Collected handles: one that is open, one that runs, one that is closed.
for _, name in ipairs({ 'new_timer', 'new_pipe', 'new_tcp', 'new_udp', 'new_idle', 'new_check', 'new_prepare', 'new_fs_event', 'new_fs_poll', 'new_signal' }) do
  do local h = uv[name]() h = nil end
  do local h = uv[name]() h:close() h = nil end
  collectgarbage() collectgarbage()
  uv.run('nowait')
  collectgarbage()
  log(name, 'collected')
end
local ticks = 0
do local t = uv.new_timer() t:start(1, 1, function() ticks = ticks + 1 if ticks == 3 then t:close() end end) end
collectgarbage() collectgarbage()
wait(function() return ticks == 3 end)

-- An error in a callback, and a callback that changes its own function.
do
  local t = uv.new_timer()
  local order = {}
  t:start(0, 1, function()
    order[#order + 1] = 1
    t:start(0, 0, function() order[#order + 1] = 2 t:close(function() order[#order + 1] = 3 end) end)
    collectgarbage()
  end)
  wait(function() return #order == 3 end)
  log(order)
  local again = uv.new_timer()
  try('again before start', again.again, again)
  log(again:get_repeat(), again:set_repeat(7), again:get_repeat(), again:get_due_in(), again:stop(), again:stop())
  again:close()
  try('start of a closing timer', again.start, again, 1, 0, function() end)
end

-- Streams: a pipe pair, a server that is closed in its own callback, writes after the end.
do
  local fds = uv.pipe({ nonblock = true }, { nonblock = true })
  local r, w = uv.new_pipe(), uv.new_pipe(false)
  log('open', r:open(fds.read), w:open(fds.write), r:is_readable(), w:is_writable())
  local got, over = {}, false
  r:read_start(function(err, data)
    got[#got + 1] = text(err) .. ':' .. text(data and #data)
    if not data then r:read_stop() r:close(function() over = true end) end
  end)
  local req = w:write({ 'ab', '', 'cde' }, function(err) log('written', err) end)
  log('request', req, req:get_type())
  try('request cancelled', req.cancel, req)
  log('try_write', w:try_write('xy'), w:get_write_queue_size())
  w:shutdown(function(err) log('shut down', err) w:close(function() log('writer closed') end) end)
  wait(function() return over and w:is_closing() end)
  try('ended request', req.get_type, req)
  log(table.concat(got, ' '))
  try('write to a closed pipe', w.write, w, 'x')
  try('read of a closed pipe', r.read_start, r, function() end)
  try('bad data', w.write, w, { 'a', {} })
end
do
  -- The kernel decides which side hears of the connection first: the texts are logged later.
  local server, seen, over, accepted, connected = uv.new_tcp(), {}, 0, nil, nil
  log(server:bind('127.0.0.1', 0), server:nodelay(true), server:keepalive(false))
  local address = server:getsockname()
  log(address.family, address.ip, address.port > 0)
  server:listen(8, function(err)
    local peer = uv.new_tcp()
    accepted = { tostring(err), server:accept(peer), peer:getsockname().ip, peer:getpeername().ip }
    server:close(function() over = over + 1 end)
    peer:read_start(function(e, data)
      seen[#seen + 1] = data or 'end'
      if data then peer:write('echo ' .. data) else peer:close(function() over = over + 1 end) end
    end)
  end)
  local client = uv.new_tcp()
  client:connect('127.0.0.1', address.port, function(err)
    connected = tostring(err)
    client:write('hello')
    client:read_start(function(e, data)
      log('client got', e, data)
      client:shutdown(function() client:close(function() over = over + 1 end) end)
    end)
  end)
  wait(function() return over == 3 end)
  log(seen, accepted, connected)
  local refused, answer = uv.new_tcp(), nil
  refused:connect('127.0.0.1', address.port, function(err) answer = err refused:close() end)
  wait(function() return answer end)
  log('refused', answer)
  local pending, last = uv.new_tcp(), nil
  pending:connect('127.0.0.1', address.port, function(err) last = err end)
  pending:close()
  wait(function() return last end)
  log('closed while connecting', last)
  local reset = uv.new_tcp()
  log('reset without a socket', reset:close_reset(function() log('never') end))
  reset:bind('127.0.0.1', 0)
  log('reset', reset:close_reset(function() last = 'reset' end))
  try('reset twice', reset.close_reset, reset)
  wait(function() return last == 'reset' end)
end
do
  local a, b, got = uv.new_udp({ family = 'inet', mmsgs = 4 }), uv.new_udp(), 0
  log(a:bind('127.0.0.1', 0), a:getsockname().ip)
  local port = a:getsockname().port
  a:recv_start(function(err, data, from, flags)
    if not data then return end
    got = got + 1
    log('datagram', err, data, from.ip, from.family, flags)
    if got == 3 then a:close() end
  end)
  log('sent', b:try_send('one', '127.0.0.1', port))
  b:send({ 'tw', 'o' }, '127.0.0.1', port, function(err) log('send', err) b:try_send('', '127.0.0.1', port) end)
  wait(function() return got == 3 end)
  log(b:connect('127.0.0.1', port), b:getpeername().ip, b:connect(nil, nil), b:get_send_queue_size(), b:get_send_queue_count())
  b:close()
end

-- Processes.
do
  local h, pid, code
  h, pid = uv.spawn('sh', { args = { '-c', 'exit 3' } }, function(c, s) code = { c, s } h:close() end)
  log(h, pid == h:get_pid())
  wait(function() return code end)
  log(code)
  try('process that does not exist', uv.spawn, '/no/such/file', {}, function() log('never') end)
  local pipe, chunks, status = uv.new_pipe(), {}, nil
  local child = uv.spawn('cat', { stdio = { pipe, nil, nil } }, function(c, s) status = { c, s } end)
  log('killed', child:kill('sigterm'))
  wait(function() return status end)
  log(status)
  try('kill of an ended process', child.kill, child, 15)
  child:close() pipe:close()
  local quiet = uv.spawn('true', {})
  quiet = nil
  collectgarbage()
end

-- Watchers.
do
  local e, p, events = uv.new_fs_event(), uv.new_fs_poll(), {}
  try('path before start', e.getpath, e)
  try('poll path before start', p.getpath, p)
  log('start', e:start('.', {}, function(err, name)
    -- The system can also tell of files that were made right before the start.
    if name == 'file' and not e:is_closing() then events.name = name e:close() end
  end), e:getpath())
  log('poll', p:start('file', 10, function(err, old, new)
    -- The file is empty for a moment while it is written.
    events.old = events.old or old.size
    if new.size > 0 then events.new = new.size p:close() end
  end), p:getpath())
  try('missing directory', function() return uv.new_fs_event():start('none', {}, function() end) end)
  vim.defer_fn(function() vim.fn.writefile({ 'longer text' }, 'file') end, 50)
  wait(function() return events.name and events.new end)
  log(events.name, events.old, events.new)
end

-- Requests.
do
  local n = 0
  local function count(what) return function(...) n = n + 1 log(what, ...) end end
  uv.random(0, 0, count('random 0'))
  wait(function() return n == 1 end)
  uv.random(8, 0, function(err, bytes) n = n + 1 log('random 8', err, #bytes) end)
  wait(function() return n == 2 end)
  uv.getnameinfo({ ip = '127.0.0.1', port = 0 }, function(err, host) n = n + 1 log('name', err, type(host)) end)
  wait(function() return n == 3 end)
  uv.getaddrinfo('127.0.0.1', nil, { socktype = 'stream' }, function(err, list) n = n + 1 log('address', err, list[1].addr) end)
  wait(function() return n == 4 end)
  uv.fs_stat('none', count('stat'))
  wait(function() return n == 5 end)
  uv.fs_rename('none', 'other', count('rename'))
  wait(function() return n == 6 end)
  uv.fs_access('file', 'R', count('access'))
  wait(function() return n == 7 end)
  log(#uv.getnameinfo({ ip = '127.0.0.1' }) > 0, uv.getaddrinfo('127.0.0.1', nil, { socktype = 'stream' })[1].addr)
  log(uv.fs_stat('none')) log(uv.fs_rename('none', 'other')) log(uv.fs_access('none', 'R')) log(uv.fs_open('none', 'r', 0))
  local fd = uv.fs_open('data', 'w+', 420)
  log(uv.fs_write(fd, { 'ab', 'cd' }, 0), uv.fs_read(fd, 10, 0), uv.fs_read(fd, 0, 0), uv.fs_read(fd, 2, 3), uv.fs_ftruncate(fd, 1), uv.fs_fstat(fd).size)
  uv.fs_read(fd, 4, 0, function(err, data) log('read', err, data) uv.fs_close(fd, count('fd closed')) end)
  wait(function() return n == 8 end)
  local scan = uv.fs_scandir('tree')
  log(scan, uv.fs_scandir_next(scan)) log(uv.fs_scandir_next(scan)) log(uv.fs_scandir_next(scan))
  uv.fs_scandir('tree', function(err, req) log('scan', err, uv.fs_scandir_next(req)) n = n + 1 end)
  wait(function() return n == 9 end)
  uv.fs_scandir('none', function(err, req) log('no scan', err, req) n = n + 1 end)
  wait(function() return n == 10 end)
  local dir = uv.fs_opendir('tree', nil, 1)
  log(#dir:readdir(), dir:readdir() ~= nil, dir:readdir(), dir:closedir())
  try('bad request', uv.cancel, 'x')
end

-- Workers and async handles from another thread.
do
  local result, sent
  local work = uv.new_work(function(a, b) return a + b, 'text', nil, true end, function(...) result = { ... } end)
  log(work:queue(1, 2))
  wait(function() return result end)
  log(result)
  local async
  async = uv.new_async(function(...) sent = { ... } async:close() end)
  local thread = uv.new_thread(function(a, n) a:send('from', n) end, async, 5)
  log('joined', thread:join())
  wait(function() return sent end)
  log(sent)
end

-- The loop.
do
  local kinds, t = {}, uv.new_timer()
  uv.walk(function(h) if h == t then kinds[#kinds + 1] = h:get_type() if not h:is_closing() then h:close() end end end)
  log('walked', kinds)
  uv.walk(function(h) if not h:is_closing() then collectgarbage() end end)
  local before = uv.now()
  uv.update_time()
  log(uv.now() >= before, uv.loop_alive(), uv.backend_timeout() ~= nil, type(uv.backend_fd()), uv.loop_mode())
  local inner = uv.new_timer()
  inner:start(0, 0, function() log('inside', uv.run('nowait')) inner:close() log(uv.loop_mode()) end)
  wait(function() return inner:is_closing() end)
end
finish()
"""
# Handles of every type that are open when the editor ends.
AT_END = r"""
keep = {}
for _, name in ipairs({ 'new_timer', 'new_pipe', 'new_tcp', 'new_udp', 'new_idle', 'new_check', 'new_prepare', 'new_fs_event', 'new_fs_poll', 'new_signal' }) do
  keep[#keep + 1] = uv[name]()
end
keep[1]:start(0, 1, function() end)
keep[7]:start(function() end)
keep[6]:start(function() end)
keep[8]:start('.', {}, function() end)
keep[9]:start('file', 5, function() end)
keep[10]:start('sigusr2', function() end)
keep[2]:bind('sock') keep[2]:listen(1, function() end)
keep[3]:bind('127.0.0.1', 0) keep[3]:listen(1, function() end)
keep[4]:bind('127.0.0.1', 0) keep[4]:recv_start(function() end)
keep[11] = uv.new_async(function() end) keep[11]:send()
keep[12] = uv.fs_scandir('tree')
uv.fs_stat('file', function() end)
uv.new_timer():close(function() log('closed at the end') end)
vim.api.nvim_create_autocmd('VimLeave', { callback = function() keep[1]:close() uv.new_timer():start(0, 0, function() end) end })
log('open at the end')
finish()
"""
END = r"""
end
local ok, err = pcall(main)
if not ok then log('error in the script', err) vim.cmd('cquit') end
"""
# nvim ends with a segmentation fault here: only rvim runs it, and has to reach the last line.
BY_HAND = r"""
local h = uv.new_timer()
local gc = getmetatable(h).__gc
try('finalizer called by hand', gc, h)
try('its handle', h.is_active, h)
try('its close', h.close, h)
uv.run('nowait') uv.run('nowait')
try('its handle after the close', h.is_active, h)
try('finalizer again', gc, h)
try('finalizer of a string', gc, 'x')
local scan = uv.fs_scandir('tree')
gc = getmetatable(scan).__gc
gc(scan)
try('scan after its finalizer', uv.fs_scandir_next, scan)
try('finalizer again', gc, scan)
finish()
"""
BY_HAND_LINES = [
    "finalizer called by hand true",
    "its handle true false",
    "its close true",
    "its handle after the close false bad argument #1 to '?' (Expected uv_handle userdata)",
    "finalizer again true",
    "finalizer of a string true",
    "scan after its finalizer true nil EINVAL: invalid argument EINVAL",
    "finalizer again true",
    "last line",
    "exit 0",
    "stderr b''",
]


# A handle between its close() and its close callback. nvim answers 0 to the calls of STARTS and
# leaves the freed handle in a list of its loop, so only rvim runs them: the answer is the one of
# nvim 0.12.6, and the handle does not become active.
CLOSED_STARTS = r"""
local function ran() log('a callback of a closed handle ran') end
local function closed(what, make, start)
  local h = make()
  h:close()
  try(what, start, h)
  log(what, 'active', h:is_active())
  uv.run('nowait') uv.run('nowait')
end
local none = { 'idle', 'check', 'prepare' }
for _, kind in ipairs(none) do
  closed(kind, uv['new_' .. kind], function(h) return h:start(ran) end)
end
local ends = uv.pipe()
local function poll() return uv.new_poll(ends.read) end
closed('poll', poll, function(h) return h:start('r', ran) end)
closed('poll stop', poll, function(h) return h:stop() end)
closed('signal', uv.new_signal, function(h) return h:start('sigusr1', ran) end)
closed('signal oneshot', uv.new_signal, function(h) return uv.signal_start_oneshot(h, 'sigusr1', ran) end)
closed('signal stop', uv.new_signal, function(h) return h:stop() end)
closed('fs_event', uv.new_fs_event, function(h) return h:start('.', {}, ran) end)
closed('fs_poll', uv.new_fs_poll, function(h) return h:start('.', 10, ran) end)
closed('pipe open', uv.new_pipe, function(h) return h:open(ends.read) end)
closed('tcp open', uv.new_tcp, function(h) return h:open(uv.socketpair()[1]) end)
closed('udp open', uv.new_udp, function(h) return h:open(uv.socketpair('dgram')[1]) end)
closed('udp bind', uv.new_udp, function(h) return h:bind('127.0.0.1', 0) end)
closed('udp connect', uv.new_udp, function(h) return h:connect('127.0.0.1', 9) end)
closed('udp recv_start', uv.new_udp, function(h) return h:recv_start(ran) end)
closed('udp membership', uv.new_udp, function(h) return h:set_membership('224.0.0.1', '127.0.0.1', 'join') end)
closed('udp source', uv.new_udp, function(h)
  return h:set_source_membership('224.0.0.1', '127.0.0.1', '127.0.0.1', 'join')
end)
local server = uv.new_pipe()
server:bind('closed.sock')
server:listen(4, function() end)
local caller = uv.new_pipe()
local connected = false
caller:connect('closed.sock', function() connected = true end)
wait(function() return connected end)
closed('accept', uv.new_pipe, function(h) return server:accept(h) end)
for _ = 1, 20 do collectgarbage() uv.run('nowait') end
finish()
"""
STARTS = (
    "idle", "check", "prepare", "poll", "poll stop", "signal", "signal oneshot", "signal stop",
    "fs_event", "fs_poll", "pipe open", "tcp open", "udp open", "udp bind", "udp connect",
    "udp recv_start", "udp membership", "udp source", "accept",
)
CLOSED_START_LINES = [
    line
    for name in STARTS
    for line in (*(["done in time true line N"] if name == "accept" else []), f"{name} true 0", f"{name} active false")
] + ["last line", "exit 0", "stderr b''"]
# A request on such a handle runs until the handle is closed, and its callback comes before the one of
# close(). In the first ones nvim leaves nothing of the freed handle in its loop: both editors run them.
REQUEST = r"""
local function request(what, make, call, before)
  local h = make()
  if before then before(h) end
  local order = {}
  local function note(name) return function(e) order[#order + 1] = name .. ' ' .. tostring(e) end end
  h:close(note('closed'))
  try(what, function() call(h, note, function(...)
    log(what, 'gives', type(...) == 'userdata' and 'a request' or ..., select(2, ...))
  end) end)
  wait(function() return order[#order] == 'closed nil' end)
  log(what, table.concat(order, ', '))
end
local to = uv.new_udp() to:bind('127.0.0.1', 0)
local port = to:getsockname().port
local function peer(h) h:connect('127.0.0.1', port) end
"""
CLOSED_REQUESTS = REQUEST + r"""
request('pipe connect', uv.new_pipe, function(h, cb, gives) gives(h:connect('absent.sock', cb('ran'))) end)
request('pipe connect2', uv.new_pipe, function(h, cb, gives)
  gives(h:connect2('absent.sock', 8, cb('flag')))
  gives(h:connect2('absent.sock', nil, cb('ran')))
end)
request('pipe without callback', uv.new_pipe, function(h, _, gives) gives(h:connect('absent.sock')) end)
request('tcp refused', uv.new_tcp, function(h, cb, gives)
  gives(h:write('x', cb('write')))
  gives(h:connect('127.0.0.1', 1, cb('ran')))
  gives(h:connect('127.0.0.1', 1, cb('again')))
  gives(h:try_write('x'))
  gives(h:shutdown(cb('shutdown')))
end)
request('udp', uv.new_udp, function(h, cb, gives)
  gives(h:send('abc', '127.0.0.1', port, cb('ran')))
  gives(h:get_send_queue_size(), h:get_send_queue_count())
  gives(h:try_send('x', '127.0.0.1', port))
end)
request('udp nowhere', uv.new_udp, function(h, cb, gives)
  gives(h:send('abc', nil, nil, cb('ran')))
  gives(h:try_send('abc', nil, nil))
  gives(h:try_send2({ { data = 'x', addr = { ip = '127.0.0.1', port = port } } }))
end)
request('udp bound', uv.new_udp, function(h, cb, gives)
  gives(h:send('abc', '127.0.0.1', port, cb('ran')))
end, function(h) h:bind('127.0.0.1', 0) end)
request('udp connected', uv.new_udp, function(h, cb, gives)
  gives(h:try_send('abc', nil, nil))
  gives(h:try_send('abc', '127.0.0.1', port))
  gives(h:send('abc', '127.0.0.1', port, cb('addressed')))
  gives(h:send('abc', nil, nil, cb('ran')))
end, peer)
request('udp try_send', uv.new_udp, function(h, _, gives) gives(h:try_send('abc', '127.0.0.1', port)) end)
request('tcp before', uv.new_tcp, function(h, cb, gives)
  gives(h:connect('127.0.0.1', 1, cb('late')))
end, function(h) h:connect('127.0.0.1', 1, function(e) log('tcp before', e) end) end)
finish()
"""
# nvim answers the same, and then uses the freed handle.
CLOSED_REQUESTS_OWN = REQUEST + r"""
request('udp two', uv.new_udp, function(h, cb, gives)
  gives(h:send('abc', '127.0.0.1', port, cb('one')))
  gives(h:send('de', '127.0.0.1', port, cb('two')))
  gives(h:get_send_queue_size(), h:get_send_queue_count())
end)
request('udp before', uv.new_udp, function(h, cb, gives)
  gives(h:send('abc', '127.0.0.1', port, cb('late')))
end, function(h) h:send('abc', '127.0.0.1', port, function(e) log('udp before', e) end) end)
local h = uv.new_udp()
h:close(function() log('in the close callback', h:send('abc', '127.0.0.1', port, function() log('ran') end)) end)
uv.run('nowait')
finish()
"""
CLOSED_REQUESTS_OWN_LINES = [
    "udp two gives 0", "udp two gives 0", "udp two gives 5 2", "udp two true", "done in time true line N",
    "udp two one nil, two ECANCELED, closed nil",
    "udp before gives 0", "udp before true", "udp before nil", "done in time true line N",
    "udp before late ECANCELED, closed nil",
    "in the close callback nil ECANCELED: operation canceled ECANCELED", "last line", "exit 0", "stderr b''",
]
# nvim refuses these calls on such a handle: both editors run them.
CLOSED_REFUSED = r"""
local function closed(what, make, call)
  local h = make()
  h:close()
  try(what, call, h)
  log(what, 'active', h:is_active())
  uv.run('nowait') uv.run('nowait')
end
local function ran() log('a callback of a closed handle ran') end
closed('timer', uv.new_timer, function(h) return h:start(0, 0, ran) end)
closed('timer again', uv.new_timer, function(h) return h:again() end)
closed('pipe bind', uv.new_pipe, function(h) return h:bind('refused.sock') end)
closed('pipe listen', uv.new_pipe, function(h) return h:listen(1, ran) end)
closed('read_start', uv.new_pipe, function(h) return h:read_start(ran) end)
closed('read_stop', uv.new_pipe, function(h) return h:read_stop() end)
closed('write', uv.new_pipe, function(h) return h:write('x') end)
closed('try_write', uv.new_pipe, function(h) return h:try_write('x') end)
closed('shutdown', uv.new_pipe, function(h) return h:shutdown() end)
closed('accept', uv.new_pipe, function(h) return h:accept(uv.new_pipe()) end)
closed('tcp bind', uv.new_tcp, function(h) return h:bind('127.0.0.1', 0) end)
closed('tcp listen', uv.new_tcp, function(h) return h:listen(1, ran) end)
closed('udp ttl', uv.new_udp, function(h) return h:set_ttl(3) end)
closed('udp broadcast', uv.new_udp, function(h) return h:set_broadcast(true) end)
closed('udp recv_stop', uv.new_udp, function(h) return h:recv_stop() end)
closed('fileno', uv.new_udp, function(h) return h:fileno() end)
closed('fs_event stop', uv.new_fs_event, function(h) return h:stop() end)
closed('fs_poll stop', uv.new_fs_poll, function(h) return h:stop() end)
closed('ref', uv.new_idle, function(h) h:ref() return h:has_ref() end)
closed('unref', uv.new_idle, function(h) h:unref() return h:has_ref() end)
finish()
"""


FILES = r"""
local dir = vim.fn.tempname()
assert(uv.fs_mkdir(dir, 448))
local function clean(...)
  local t = {}
  for i = 1, select('#', ...) do t[i] = (text((select(i, ...))):gsub(vim.pesc(dir), 'DIR'):gsub('/no/%w+', '/no/X')) end
  return unpack(t, 1, select('#', ...))
end
local function both(name, ...)
  local args, n = { ... }, select('#', ...)
  log(name, clean(pcall(uv[name], unpack(args, 1, n))))
  local ended, req = false, nil
  args[n + 1] = function(...)
    log(name, 'callback', clean(...))
    log('in it', pcall(uv.cancel, req))
    ended = true
  end
  req = uv[name](unpack(args, 1, n + 1))
  log(type(req), (tostring(req):gsub(':.*', '')), uv.req_get_type(req))
  wait(function() return ended end)
  log('after it', pcall(uv.cancel, req))
  log('next', pcall(uv.fs_scandir_next, req))
end
local none, one = dir .. '/none', dir .. '/one'
local f = assert(io.open(one, 'w')) f:write('12345\n\0end') f:close()
both('fs_access', one, 'R') both('fs_access', none, 'R')
both('fs_realpath', none) both('fs_readlink', one) both('fs_open', none, 'r', 438)
both('fs_rename', none, dir .. '/two') both('fs_link', none, dir .. '/two')
both('fs_copyfile', none, dir .. '/two', nil) both('fs_symlink', one, dir, nil)
both('fs_mkdir', dir, 448) both('fs_rmdir', none) both('fs_unlink', none) both('fs_unlink', none .. '\0x')
both('fs_mkdtemp', dir .. '/no/XXXXXX') both('fs_mkstemp', dir .. '/no/XXXXXX') both('fs_mkdtemp', 'x')
both('fs_stat', none) both('fs_fstat', 9999) both('fs_close', 9999) both('fs_read', 9999, 4, 0)
both('fs_write', 9999, 'x', 0) both('fs_write', 9999, { 'x', 'y' }, 0) both('fs_utime', none, 1, 1)
both('fs_opendir', none) both('fs_scandir', none)
log('mkdtemp', #(uv.fs_mkdtemp(dir .. '/dXXXXXX')) == #dir + 8)
local fd, path = uv.fs_mkstemp(dir .. '/fXXXXXX')
log('mkstemp', type(fd), #path == #dir + 8, uv.fs_write(fd, { 'ab', '', 'c\0d' }, 0), uv.fs_read(fd, 100, 1))
log('read', uv.fs_read(fd, 0, 0), uv.fs_read(fd, 100, 50), pcall(uv.fs_read, fd, -1, 0))
log('fields', uv.fs_stat(one).size, uv.fs_fstat(fd).size, uv.fs_statfs(dir).bsize == uv.fs_statfs('/').bsize)
log('close', uv.fs_close(fd))
-- Many strings, which only the request holds.
local big = assert(uv.fs_open(dir .. '/big', 'w+', 438))
local wrote
uv.fs_write(big, vim.tbl_map(function(i) return ('%05d'):format(i) end, vim.fn.range(1, 300)), 0, function(...) wrote = { ... } end)
collectgarbage() collectgarbage()
wait(function() return wrote ~= nil end)
log('wrote', wrote, vim.fn.sha256(uv.fs_read(big, 5000, 0)))
local got
uv.fs_read(big, 1500, 0, function(...) got = { ... } end)
collectgarbage() collectgarbage()
wait(function() return got ~= nil end)
log('got', got[1], #got[2], uv.fs_close(big))
-- A scandir that is read in turns, and after its end.
for _, name in ipairs({ 'a', 'b' }) do uv.fs_mkdir(dir .. '/' .. name, 448) end
local names, scan = {}, uv.fs_scandir(dir)
log(type(scan), (tostring(scan):gsub(':.*', '')), uv.req_get_type(scan))
while true do
  local name, kind = uv.fs_scandir_next(scan)
  if not name then break end
  names[#names + 1] = (#name == 7 and name:sub(1, 1) or name) .. ' ' .. tostring(kind)
  collectgarbage('step')
end
table.sort(names)
log('names', names, uv.fs_scandir_next(scan))
local count
uv.fs_scandir(dir, function(err, s)
  count = 0
  while uv.fs_scandir_next(s) do count = count + 1 end
  log('scandir callback', err, count)
end)
collectgarbage() collectgarbage()
wait(function() return count ~= nil end)
for _, bad in ipairs({ 1, 'x', {}, io.stdout }) do
  try('next', uv.fs_scandir_next, bad) try('cancel', uv.cancel, bad)
end
-- Directories: closed twice, read while a read runs, collected while a read runs.
local d = assert(uv.fs_opendir(dir, nil, 100))
log('readdir', #d:readdir(), d:readdir(), pcall(d.closedir, d))
try('closed', d.readdir, d)
d = assert(uv.fs_opendir(dir, nil, 2))
local entries
log('pending', type(d:readdir(function(err, list) entries = #list log('entries', err, #list, d:closedir()) end)))
wait(function() return entries ~= nil end)
for _ = 1, 20 do
  local gone
  uv.fs_opendir(dir, function(_, x) x:readdir(function(err, list) gone = #list end) end, 3)
  collectgarbage() collectgarbage()
  if not vim.wait(20000, function() return gone ~= nil end, 1) then log('lost') end
end
try('no entries', function() return uv.fs_opendir(dir, nil, 0):readdir() end)
try('too many', uv.fs_opendir, dir, nil, -1) log('too many', clean(pcall(uv.fs_opendir, none, nil, -1)))
-- An old request does not become a new one that has its memory.
local old
uv.fs_stat(one, function() end)
old = uv.fs_stat(one, function() end)
vim.wait(20)
wait(function() return not pcall(uv.cancel, old) end)
local fresh = {}
for i = 1, 200 do fresh[i] = uv.fs_stat(one, function() end) end
try('old', uv.cancel, old)
local left = 0
for i = 1, 100 do uv.fs_stat(one, function() left = left + 1 end) end
wait(function() return left == 100 end)
local found
uv.getaddrinfo('127.0.0.1', '80', { socktype = 'stream', numerichost = true }, function(...) found = { ... } end)
wait(function() return found ~= nil end)
log('address', found, uv.getaddrinfo('127.0.0.1', nil, { socktype = 'stream' }))
log('name', uv.getnameinfo({ ip = '127.0.0.1', port = 80 }))
local bytes
uv.random(16, nil, function(err, b) bytes = b log('random', err, #b) end)
wait(function() return bytes ~= nil end)
-- The editor ends with requests that run.
uv.fs_scandir(dir, function() end)
for _ = 1, 50 do uv.fs_read(0, 0, 0, function() end) uv.fs_stat(one, function() end) end
finish()
"""
def run(binary: Path, tmp: Path, tag: str, script: str) -> list[str]:
    work = tmp / tag
    (work / "tree/a").mkdir(parents=True)
    (work / "tree/b").write_text("", encoding="utf-8")
    (work / "file").write_text("text", encoding="utf-8")
    probe, out = tmp / f"{tag}.lua", tmp / f"{tag}.out"
    probe.write_text(PRELUDE + script + END, encoding="utf-8")
    end = subprocess.run(
        [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", probe],
        cwd=work, env=editor_env(binary, work, PARITY_OUT=str(out)), stdin=subprocess.DEVNULL,
        capture_output=True, timeout=90, check=False,
    )
    lines = out.read_text(encoding="utf-8", errors="replace").splitlines()
    assert "last line" in lines, f"{tag} ended early ({end.returncode}): {lines[-3:]} {end.stderr[-2000:]!r}"
    return [*lines, f"exit {end.returncode}", f"stderr {end.stderr!r}"]


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    checked = 0
    for name, script in (("main", MAIN), ("end", AT_END), ("refused", CLOSED_REFUSED), ("requests", CLOSED_REQUESTS), ("files", FILES)):
        with tempfile.TemporaryDirectory(prefix="parity-") as tmp:
            want = run(ORACLE, Path(tmp), f"nvim-{name}", script)
            have = run(binary, Path(tmp), f"rvim-{name}", script)
        wrong = [f"nvim: {w}\n  rvim: {h}" for w, h in zip(want, have) if w != h]
        assert not wrong, f"{name}: {len(wrong)} lines differ:\n" + "\n".join(wrong[:20])
        assert len(want) == len(have), f"{name}: {len(want)} lines in nvim, {len(have)} in rvim"
        checked += len(want)
    with tempfile.TemporaryDirectory(prefix="parity-") as tmp:
        have = run(binary, Path(tmp), "by-hand", BY_HAND)
    assert have == BY_HAND_LINES, "\n".join(have)
    with tempfile.TemporaryDirectory(prefix="parity-") as tmp:
        have = run(binary, Path(tmp), "closed", CLOSED_STARTS)
    have = [re.sub(r"line \d+$", "line N", line) for line in have]
    wrong = [f"want: {w}\n  rvim: {h}" for w, h in zip(CLOSED_START_LINES, have) if w != h]
    assert not wrong and len(have) == len(CLOSED_START_LINES), "\n".join(wrong or have)
    with tempfile.TemporaryDirectory(prefix="parity-") as tmp:
        have = run(binary, Path(tmp), "requests", CLOSED_REQUESTS_OWN)
    have = [re.sub(r"line \d+$", "line N", line) for line in have]
    assert have == CLOSED_REQUESTS_OWN_LINES, "\n".join(have)
    print(f"uv_handle_lifecycle_parity: {checked} lines are equal")


if __name__ == "__main__":
    main()
