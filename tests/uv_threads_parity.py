#!/usr/bin/env python3
"""Threads of vim.uv: stack sizes, no memory left, the own thread, ids that are over, workers with open handles, as in nvim 0.12.6.

A stack size below zero ended the editor with a signal. A thread that ran out of memory left through pthread_exit(), which a
joiner of a std thread takes for a panic. The thread that closed the state of a worker did not know the loop of its handles.

usage: uv_threads_parity.py <binary>
"""

import sys

from _same_answers import compare

SCRIPT = r"""
lua << EOF
local uv, out = vim.uv, {}
local function text(v) return (tostring(v):gsub('0x%x+', 'PTR')) end
local function t(name, f, ...)
  local r = { pcall(f, ...) }
  for i = 1, 4 do r[i] = text(r[i]):gsub('^.-:%d+: ', '') end
  out[#out + 1] = name .. ': ' .. table.concat(r, ' | ')
end
local function nop() end
local function run(opts, f, ...) local thread, message = uv.new_thread(opts, f, ...) if not thread then return 'none', message end return thread:join() end
for _, size in ipairs({ 0, 1, 65536, 100000, 1048576, 16777216, -1, 1.5 }) do t('stack ' .. size, run, { stack_size = size }, nop) end
for _, size in ipairs({ 'x', true, {} }) do t('stack ' .. type(size), run, { stack_size = size }, nop) end
t('deep', run, {}, function() local function f(n) return n > 0 and (string.gsub('a', 'a', function() return f(n - 1) end)) or 'x' end f(150) end)
t('no memory', run, {}, function() return #(('xx'):rep(2 ^ 30)) end)
t('after it', run, {}, function() io.open('ran-1', 'w'):close() end)
-- A callback without memory ends the thread there: nothing after uv.run() runs, no pcall() goes on, no later callback.
for _, how in ipairs({ 'plain', 'pcall', 'xpcall', 'nested' }) do
  t('no memory in a callback, ' .. how, run, {}, function(how)
    local uv = vim.uv
    local function put(name) io.open(name, 'w'):close() end
    uv.new_timer():start(1, 0, function() return #(('xx'):rep(2 ^ 30)) end)
    uv.new_timer():start(30, 0, function() put('later-' .. how) end)
    if how == 'plain' then uv.run() end
    if how == 'pcall' then pcall(uv.run) end
    if how == 'xpcall' then xpcall(uv.run, function() put('handler-' .. how) end) end
    if how == 'nested' then pcall(function() pcall(uv.run) put('inner-' .. how) end) end
    put('after-' .. how)
  end, how)
end
out[#out + 1] = 'files: ' .. table.concat(vim.fn.sort(vim.fn.glob('*-*', false, true)), ' ')
local over = uv.new_thread(nop)
over:join()
for _, name in ipairs({ 'join', 'detach' }) do t('over ' .. name, over[name], over) end
t('over text', tostring, over)
for _, name in ipairs({ 'join', 'detach', 'equal', 'getname', 'getpriority', 'setpriority', 'getaffinity', 'setaffinity' }) do
  local f = uv['thread_' .. name]
  t(name .. ' of nothing', f) t(name .. ' of 1', f, 1) t(name .. ' of a table', f, {})
end
t('affinity', uv.thread_setaffinity, over, over)
local me = uv.thread_self()
t('own join', me.join, me)
t('own detach', me.detach, me)
t('own detach, another object', uv.thread_detach, uv.thread_self())
t('own detach, again', me.detach, me)
-- A thread that detached itself is so for the object it was started with too.
local quiet = uv.new_thread(function()
  local uv = vim.uv
  local file = io.open('ran-own', 'w')
  for _, name in ipairs({ 'detach', 'detach' }) do file:write(tostring((select(3, uv.thread_self()[name](uv.thread_self())))), ' ') end
  file:close()
end)
uv.sleep(300)
t('join of a detached thread', quiet.join, quiet)
t('what it saw', function() return vim.fn.readfile('ran-own')[1] end)
t('name of a thread that is over', uv.thread_getname, over)
t('worker with a timer', function()
  local thread = uv.new_thread(function()
    local uv = vim.uv
    uv.new_work(function() vim.uv.new_timer():start(10000, 0, function() end) end, function() end):queue()
    uv.run()
  end)
  return thread:join()
end)
for _, value in ipairs({ 2 ^ 31, 2 ^ 32, 2 ^ 31 - 1, -1, 0, -2 ^ 31 - 1, 1e300, 'x' }) do
  t('semaphore ' .. value, function() return type(uv.new_sem(value)) end)
end
-- A thread that ended by itself stays who it is (#919); after a join or a detach it is nobody.
local gates, open, threads, was = {}, 2, {}, {}
for i = 1, 2 do
  gates[i] = uv.new_sem(0)
  local a a = uv.new_async(function() open = open - 1 a:close() end)
  threads[i] = uv.new_thread(function(gate, x) gate:wait() x:send() end, gates[i], a)
  was[i] = tostring(threads[i])
end
local function who(name, a, b, before)
  t(name, function() return ('%s same=%s eq=%s %s self=%s'):format(text(a), tostring(a) == before, a == b, uv.thread_equal(a, b), a == uv.thread_self()) end)
end
who('it runs', threads[1], threads[2], was[1])
for _, gate in ipairs(gates) do gate:post() end
vim.wait(5000, function() return open == 0 end, 5) vim.wait(100, function() return false end, 5)
who('it ended', threads[1], threads[2], was[1])
for _, name in ipairs({ 'getpriority', 'getaffinity', 'getname', 'join', 'detach', 'join' }) do t(name .. ' of an ended thread', uv['thread_' .. name], threads[1]) who('after ' .. name, threads[1], threads[2], was[1]) end
t('setpriority of an ended thread', uv.thread_setpriority, threads[1], 0) t('setaffinity of an ended thread', uv.thread_setaffinity, threads[1], {})
t('detach of an ended thread', uv.thread_detach, threads[2]) who('the other one', threads[2], threads[1], was[2])
local joined = uv.new_thread(nop) local name = tostring(joined) t('join', joined.join, joined) who('joined', joined, threads[1], name)
local gate = uv.new_sem(0) local detached = uv.new_thread(function(x) x:wait() end, gate)
name = tostring(detached) t('detach', detached.detach, detached) who('detached', detached, joined, name) gate:post()
vim.wait(100, function() return false end, 5) who('detached and ended', detached, threads[1], name)
for name, value in vim.spairs({ pipe = uv.new_pipe(), timer = uv.new_timer(), tcp = uv.new_tcp(), number = 1, table = {} }) do
  t('queue of a ' .. name, uv.tcp_write_queue_size, value)
end
vim.g.o = out
EOF
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT, runs=2))
