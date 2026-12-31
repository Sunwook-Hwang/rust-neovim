-- Oracle test for Wave 2 #4 Core Reactor surface parity:
-- Verifies loop time/metrics, timer/idle/prepare/check/async/work lifecycle,
-- ref/unref/walk/stop semantics, and `ffi.C.uv_loop_*` compatibility probes.

local uv = require('luv')
local ffi = require('ffi')

-- Run inside a dedicated luv worker thread so the loop starts clean.
local worker = assert(uv.new_thread(function()
  local uv = require('luv')
  local order = {}

  -- 1. Timer + repeat + again
  local timer = assert(uv.new_timer())
  local ticks = 0
  assert(timer:start(1, 1, function()
    ticks = ticks + 1
    if ticks == 2 then
      table.insert(order, 'timer')
      timer:stop()
      timer:close()
    end
  end))
  assert(timer:get_repeat() == 1)

  -- 2. Idle / Prepare / Check
  local idle = assert(uv.new_idle())
  local prep = assert(uv.new_prepare())
  local chk = assert(uv.new_check())
  assert(idle:start(function()
    table.insert(order, 'idle')
    idle:stop()
    idle:close()
  end))
  assert(prep:start(function()
    table.insert(order, 'prepare')
    prep:stop()
    prep:close()
  end))
  assert(chk:start(function()
    table.insert(order, 'check')
    chk:stop()
    chk:close()
  end))

  -- 3. Async + Work threadpool
  local async_got = false
  local async
  async = assert(uv.new_async(function()
    async_got = true
    async:close()
  end))
  local work_got = nil
  local work = assert(uv.new_work(function(x)
    return x * 2
  end, function(res)
    work_got = res
    assert(async:send() == 0)
  end))
  assert(work:queue(21))

  -- 4. Ref / unref / walk
  local passive = assert(uv.new_timer())
  assert(passive:start(60000, 0, function() end))
  assert(passive:has_ref() == true)
  passive:unref()
  assert(passive:has_ref() == false)
  local walked = 0
  uv.walk(function()
    walked = walked + 1
  end)
  assert(walked >= 5, 'uv.walk must see active handles')

  uv.run('default')
  passive:close()
  uv.run('nowait')

  assert(ticks == 2, 'timer must fire twice')
  assert(async_got == true, 'async callback must fire')
  assert(work_got == 42, 'work callback must receive 42')
  assert(#order == 4, 'all 4 phase callbacks must fire')
  local metrics = assert(uv.metrics_info())
  assert(type(metrics.loop_count) == 'number' and metrics.loop_count >= 1)
  assert(type(uv.now()) == 'number' and uv.now() > 0)
end))
assert(worker:join())

-- 5. ffi.C.uv_loop_* compatibility probes
ffi.cdef([[
  size_t uv_loop_size(void);
  uint64_t uv_get_total_memory(void);
]])
assert(tonumber(ffi.C.uv_loop_size()) > 0)
assert(tonumber(ffi.C.uv_get_total_memory()) > 0)

print('REACTOR_ORACLE_PASS')
