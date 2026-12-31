-- Oracle test for pure-Rust `native/thread.rs` (Wave 1 PR 2):
-- Exercises thread create/join/detach/self/equal/name/priority, cpumask_size, and sem post/wait/trywait.

local uv = require('luv')

-- 1. Self & equality
local main_t1 = uv.thread_self()
local main_t2 = uv.thread_self()
assert(main_t1:equal(main_t2), 'thread_self must equal itself')
assert(uv.thread_equal(main_t1, main_t2), 'uv.thread_equal must match method')
assert(tostring(main_t1) == tostring(main_t2), 'tostring(thread_self) must be stable')

-- 2. Semaphore init / trywait / post / wait
local sem = uv.new_sem(1)
assert(sem:trywait() == true, 'sem(1) first trywait should succeed')
assert(sem:trywait() == false, 'sem(0) second trywait should return false')
sem:post()
sem:wait()
assert(sem:trywait() == false, 'sem should be empty after wait')

-- 3. Cross-thread semaphore coordination + name + priority
local gate = uv.new_sem(0)
local worker = uv.new_thread({ stack_size = 256 * 1024 }, function(s)
  local luv = require('luv')
  local me = luv.thread_self()
  assert(luv.thread_setname('rvi-oracle'))
  assert(luv.thread_getname(me) == 'rvi-oracle')
  local prio = assert(me:getpriority())
  assert(type(prio) == 'number')
  s:wait()
end, gate)

assert(not worker:equal(main_t1), 'worker thread must differ from main thread')
assert(worker:setpriority(uv.constants.THREAD_PRIORITY_LOWEST))
gate:post()
assert(worker:join() == true, 'first join must succeed')
assert(worker:join() == true, 'second join after join must succeed idempotently')

-- 4. Detach semantics (subsequent join/detach must return EINVAL)
local detached = uv.new_thread(function() end)
assert(detached:detach() == true, 'detach must succeed')
local ok_j, err_j = detached:join()
assert(ok_j == nil and err_j and err_j:match('^EINVAL'), 'join after detach must fail with EINVAL')
local ok_d, err_d = detached:detach()
assert(ok_d == nil and err_d and err_d:match('^EINVAL'), 'detach after detach must fail with EINVAL')

-- 5. cpumask_size (ENOTSUP on macOS, >= 1 on Linux)
local mask_size, mask_err = uv.cpumask_size()
if mask_size ~= nil then
  assert(type(mask_size) == 'number' and mask_size >= 1)
else
  assert(mask_err and mask_err:match('^ENOTSUP'), 'expected ENOTSUP on unsupported platform: ' .. tostring(mask_err))
end

print('THREAD_SYNC_ORACLE_PASS')
