-- Oracle test for pure-Rust `native/helpers.rs` (Wave 1 PR 3):
-- Exercises uv.kill, uv.disable_stdio_inheritance, uv.pipe, uv.socketpair,
-- uv.guess_handle, handle/req type names, and synchronous uv.random.

local uv = require('luv')

-- 1. uv.kill(pid, 0)
local pid = uv.os_getpid()
assert(uv.kill(pid, 0) == 0, 'uv.kill(pid, 0) must return 0')

-- 2. uv.pipe + uv.guess_handle
local fds = assert(uv.pipe({ nonblock = true }, { nonblock = true }))
assert(type(fds.read) == 'number' and type(fds.write) == 'number')
assert(uv.guess_handle(fds.read) == 'pipe', 'pipe read fd must guess as pipe')
assert(uv.guess_handle(fds.write) == 'pipe', 'pipe write fd must guess as pipe')
assert(uv.fs_close(fds.read))
assert(uv.fs_close(fds.write))

-- 3. uv.socketpair + uv.guess_handle
local sp = assert(uv.socketpair('stream', nil, { nonblock = true }, { nonblock = true }))
assert(type(sp[1]) == 'number' and type(sp[2]) == 'number')
assert(uv.guess_handle(sp[1]) == 'pipe', 'AF_UNIX stream socketpair must guess as pipe')
assert(uv.fs_close(sp[1]))
assert(uv.fs_close(sp[2]))

-- 4. uv.guess_handle on invalid fd -> nil
assert(uv.guess_handle(-1) == nil, 'invalid fd must guess as nil')

-- 5. Handle & request type names
local t = assert(uv.new_timer())
assert(uv.handle_get_type(t) == 'timer', 'handle_get_type(timer) must be timer')
t:close()
local req = assert(uv.fs_stat('.', function() end))
assert(uv.req_get_type(req) == 'fs', 'req_get_type(fs) must be fs')

-- 6. Synchronous uv.random
local r0 = assert(uv.random(0))
assert(#r0 == 0, 'uv.random(0) must return empty string')
local r32 = assert(uv.random(32))
assert(type(r32) == 'string' and #r32 == 32, 'uv.random(32) must return 32 bytes')
local r_bad, err_bad = uv.random(16, 1)
assert(r_bad == nil and err_bad and err_bad:match('^EINVAL'), 'non-zero flags must fail with EINVAL')

-- 7. uv.disable_stdio_inheritance (must not error)
uv.disable_stdio_inheritance()

print('STATELESS_HELPERS_ORACLE_PASS')
