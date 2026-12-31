local uv = require('luv')
local path = vim.fn.tempname()
local thread = assert(uv.new_thread(function(destination)
  local luv = require('luv')
  local file = assert(io.open(destination, 'wb'))
  file:write(tostring(_THREAD), ' ', tostring(vim.is_thread()), ' ', tostring(rawequal(luv, vim.uv)))
  file:close()
end, path))
assert(thread:join())
local file = assert(io.open(path, 'rb'))
local identity = file:read('*a')
file:close()
uv.fs_unlink(path)
assert(identity == 'true true true', identity)
io.stdout:write(identity .. '\n')

local function pack(...)
  return { n = select('#', ...), ... }
end
local result, fast
local work = assert(uv.new_work(function(input)
  return _THREAD, vim.is_thread(), require('luv') == vim.uv, input, nil
end, function(...)
  result, fast = pack(...), vim.in_fast_event()
end))
assert(work:queue('abc\0def'))
assert(vim.wait(2000, function() return result ~= nil end, 1))
assert(fast and result.n == 5 and result[1] and result[2] and result[3])
assert(result[4] == 'abc\0def' and result[5] == nil)
io.stdout:write('worker results and FAST callback match\n')

local worker_count
local counter = assert(uv.new_work(function()
  _G.luv_worker_fixture_count = (_G.luv_worker_fixture_count or 0) + 1
  return _G.luv_worker_fixture_count
end, function(count)
  worker_count = count
end))
for expected = 1, 2 do
  worker_count = nil
  assert(counter:queue())
  assert(vim.wait(2000, function() return worker_count ~= nil end, 1))
  assert(worker_count == expected)
end
io.stdout:write('worker state persists between requests\n')

local semaphore = assert(uv.new_sem(0))
local scoped = assert(uv.new_thread({ stack_size = '1048576' }, [[
  local semaphore = select(1, ...)
  assert(_THREAD and vim.is_thread() and select('#', ...) == 9)
  assert(select(9, ...) == 8)
  semaphore:post()
]], semaphore, 1, 2, 3, 4, 5, 6, 7, 8, 9))
assert(scoped:join())
assert(semaphore:trywait())
io.stdout:write('thread options, userdata and nine argument cap match\n')

local event_args
local event = assert(uv.new_async(function(...)
  event_args = pack(...)
end))
assert(event:send('stale'))
assert(event:send())
assert(vim.wait(1000, function() return event_args ~= nil end, 1))
assert(event_args.n == 0)
event_args = nil
assert(event:send('prefix', {}, 'ignored'))
assert(vim.wait(1000, function() return event_args ~= nil end, 1))
assert(event_args.n == 1 and event_args[1] == 'prefix')
event:close()
io.stdout:write('async coalescing and valid argument prefix match\n')

local loop_checked = assert(uv.new_sem(0))
local loop_thread = assert(uv.new_thread(function(checked)
  local luv = require('luv')
  assert(luv.loop_mode() == nil)
  local timer = assert(luv.new_timer())
  local mode, nested
  assert(timer:start(0, 0, function()
    mode = luv.loop_mode()
    timer:close()
    local function pack(...)
      return { n = select('#', ...), ... }
    end
    nested = pack(luv.run('nowait'))
  end))
  assert(luv.run() == false)
  assert(mode == 'default')
  assert(nested.n == 2 and nested[1] == nil and nested[2] == 'loop already running')
  local valid, message = pcall(luv.run, 'invalid')
  assert(not valid and message:find("invalid option 'invalid'", 1, true), message)
  valid, message = pcall(luv.loop_configure, 'invalid')
  assert(not valid and message:find("invalid option 'invalid'", 1, true), message)
  valid, message = pcall(luv.loop_configure, 'block_signal', false)
  assert(not valid and message:find('expected signal as string or number', 1, true), message)
  local _, _, code = luv.loop_configure('block_signal', 'sigint')
  assert(code == 'EINVAL', code)
  assert(luv.loop_mode() == nil)
  assert(luv.loop_close() == 0)
  assert(luv.loop_mode() == nil)
  checked:post()
end, loop_checked))
assert(loop_thread:join())
assert(loop_checked:trywait())
io.stdout:write('owned loop rejects reentry and detaches on close\n')
