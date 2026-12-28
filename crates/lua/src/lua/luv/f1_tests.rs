//! End-to-end LuaJIT VM tests for all `f1`-owned native Rust `luv` subsystems.

use super::LuvStack;
use crate::lua::stack::OwnedLuaState;

const LUA_GLOBALSINDEX: i32 = -10002;

fn new_uv_vm() -> OwnedLuaState {
    let vm = OwnedLuaState::new();
    vm.open_libs();
    let s = LuvStack::from_lua(vm.stack());
    assert_eq!(super::module::open_common_stack(s), 1);
    s.set_field(LUA_GLOBALSINDEX, c"uv");
    vm
}

fn eval_lua(vm: &OwnedLuaState, chunk: &[u8]) {
    if let Err(err) = vm.eval(chunk, c"f1_test") {
        panic!("{err}");
    }
}

#[test]
fn f1_subsystems_end_to_end() {
    let vm = new_uv_vm();
    eval_lua(
        &vm,
        br#"
-- 1. constants & errno & misc & metrics & wtf8
assert(type(uv.constants) == 'table')
assert(uv.constants.SIGINT == 2)
assert(uv.constants.O_RDONLY == 0)
assert(uv.constants.FS_UTIME_NOW == math.huge)
assert(uv.constants.FS_UTIME_OMIT ~= uv.constants.FS_UTIME_OMIT)
assert(type(uv.errno) == 'table')
assert(uv.errno.ENOENT == -2)
local err_msg, err_name = uv.translate_sys_error(2)
assert(err_name == 'ENOENT' and err_msg:find('ENOENT', 1, true), tostring(err_msg))

assert(type(uv.version()) == 'number' and uv.version() > 0)
assert(type(uv.version_string()) == 'string' and #uv.version_string() > 0)
assert(uv.hrtime() > 0)
local uptime, uptime_err = uv.uptime()
assert((type(uptime) == 'number' and uptime > 0) or (uptime == nil and type(uptime_err) == 'string'))
assert(uv.get_total_memory() > 0)
assert(uv.resident_set_memory() > 0)
local l1, l5, l15 = uv.loadavg()
assert(type(l1) == 'number' and type(l5) == 'number' and type(l15) == 'number')
assert(type(uv.cwd()) == 'string' and #uv.cwd() > 0)
assert(type(uv.exepath()) == 'string' and #uv.exepath() > 0)
assert(type(uv.os_homedir()) == 'string')
assert(type(uv.os_tmpdir()) == 'string')
assert(type(uv.os_gethostname()) == 'string')
assert(uv.os_getpid() > 0 and uv.getpid() == uv.os_getpid())
assert(uv.os_getppid() > 0)
assert(type(uv.os_uname().sysname) == 'string')
assert(type(uv.os_get_passwd().username) == 'string')
assert(#uv.cpu_info() >= 1)
assert(type(uv.interface_addresses()) == 'table')
assert(uv.available_parallelism() >= 1)
local ru = assert(uv.getrusage())
assert(type(ru.utime.sec) == 'number' and type(ru.maxrss) == 'number')
local sec, usec = assert(uv.gettimeofday())
assert(sec > 1700000000 and usec >= 0)
local mono = assert(uv.clock_gettime('monotonic'))
assert(type(mono.sec) == 'number' and type(mono.nsec) == 'number')
local rnd = assert(uv.random(16))
assert(#rnd == 16)
local rnd_async = nil
assert(uv.random(8, nil, function(err, data)
  assert(not err, tostring(err))
  rnd_async = data
end))

-- wtf8 <-> utf16
local u16 = uv.wtf8_to_utf16('hello')
assert(#u16 == 10 and uv.utf16_to_wtf8(u16) == 'hello')
assert(uv.wtf8_length_as_utf16('hello') == 5)
assert(uv.utf16_length_as_wtf8(u16) == 5)

-- 2. timer
local timer_hits = 0
local t = assert(uv.new_timer())
assert(t:start(1, 2, function()
  timer_hits = timer_hits + 1
  if timer_hits >= 2 then
    t:stop()
    t:close()
  end
end))
assert(t:get_repeat() == 2)

-- 3. idle / prepare / check
local order = {}
local idl = assert(uv.new_idle())
local prep = assert(uv.new_prepare())
local chk = assert(uv.new_check())
idl:start(function() order[#order + 1] = 'idle'; idl:stop(); idl:close() end)
prep:start(function() order[#order + 1] = 'prepare'; prep:stop(); prep:close() end)
chk:start(function() order[#order + 1] = 'check'; chk:stop(); chk:close() end)

-- 4. async
local async_got = nil
local a
a = assert(uv.new_async(function(x, y)
  async_got = tostring(x) .. ':' .. tostring(y)
  a:close()
end))
assert(a:send('ping', 42))

-- 5. TCP echo
local tcp_echo = nil
local srv = assert(uv.new_tcp())
assert(srv:bind('127.0.0.1', 0))
local port = assert(srv:getsockname()).port
assert(port > 0)
assert(srv:listen(16, function(err)
  assert(not err, tostring(err))
  local peer = assert(uv.new_tcp())
  assert(srv:accept(peer))
  peer:read_start(function(rerr, chunk)
    assert(not rerr, tostring(rerr))
    if chunk then
      peer:write(chunk, function()
        peer:close()
        srv:close()
      end)
    end
  end)
end))
local cli = assert(uv.new_tcp())
assert(cli:connect('127.0.0.1', port, function(err)
  assert(not err, tostring(err))
  assert(cli:getpeername().port == port)
  cli:read_start(function(rerr, chunk)
    assert(not rerr, tostring(rerr))
    if chunk then
      tcp_echo = chunk
      cli:close()
    end
  end)
  cli:write('hello-tcp')
end))

-- 6. UDP round-trip
local udp_got = nil
local usrv = assert(uv.new_udp())
assert(usrv:bind('127.0.0.1', 0))
local uport = assert(usrv:getsockname()).port
assert(usrv:recv_start(function(err, data, addr)
  assert(not err, tostring(err))
  if data then
    udp_got = data .. '@' .. addr.ip
    usrv:recv_stop()
    usrv:close()
  end
end))
local ucli = assert(uv.new_udp())
assert(ucli:send('hello-udp', '127.0.0.1', uport, function(err)
  assert(not err, tostring(err))
  ucli:close()
end))

-- 7. DNS sync + async
local sync_res = assert(uv.getaddrinfo('127.0.0.1', nil, { family = 'inet' }))
assert(#sync_res >= 1 and sync_res[1].addr == '127.0.0.1')
local dns_async = nil
assert(uv.getaddrinfo('127.0.0.1', nil, { family = 'inet' }, function(err, res)
  assert(not err, tostring(err))
  dns_async = res[1].addr
end))
local host_sync = assert(uv.getnameinfo({ ip = '127.0.0.1', port = 80 }))
assert(type(host_sync) == 'string' and #host_sync > 0)

-- 8. work queue
local work_got = nil
local wctx = uv.new_work(function(x, y)
  return x + y, 'ok'
end, function(sum, tag)
  work_got = tostring(sum) .. ':' .. tostring(tag)
end)
assert(uv.queue_work(wctx, 19, 23))

-- 9. thread & sem
local self_t = uv.thread_self()
assert(uv.thread_equal(self_t, uv.thread_self()))
assert(type(uv.thread_getpriority(self_t)) == 'number')
assert(type(uv.thread_getname(self_t)) == 'string')
local th = assert(uv.new_thread(function(a, b)
  local _ = a + b
end, 3, 4))
assert(th:join())
local sem = assert(uv.new_sem(0))
assert(sem:trywait() == false)
sem:post()
assert(sem:trywait() == true)

-- 10. loop_api & metrics & socketpair & poll
assert(type(uv.now()) == 'number' and uv.now() > 0)
uv.update_time()
assert(type(uv.backend_fd()) == 'number')
assert(type(uv.backend_timeout()) == 'number')
assert(uv.loop_alive() == true)
local walked = 0
uv.walk(function(h)
  assert(type(h) == 'userdata')
  walked = walked + 1
end)
assert(walked >= 1)
local mi = assert(uv.metrics_info())
assert(type(mi.loop_count) == 'number' and type(mi.events) == 'number')
assert(type(uv.metrics_idle_time()) == 'number')

-- tcp extra options & socketpair + poll
assert(srv:nodelay(true))
assert(srv:keepalive(true, 10))
assert(srv:write_queue_size() == 0)
assert(usrv:get_send_queue_size() == 0)
assert(usrv:get_send_queue_count() == 0)
local sp = assert(uv.socketpair('stream', 0, { nonblock = true }, { nonblock = true }))
assert(type(sp[1]) == 'number' and type(sp[2]) == 'number')
local ph = assert(uv.new_socket_poll(sp[1]))
local poll_seen = false
assert(ph:start('w', function(err, events)
  assert(not err, tostring(err))
  if events and events:find('w', 1, true) then
    poll_seen = true
    ph:stop()
    ph:close()
  end
end))

-- Run event loop until all handles/reqs drain
assert(uv.run('default') == false)
assert(poll_seen == true, 'poll_seen')
assert(rnd_async and #rnd_async == 8)
assert(timer_hits == 2, 'timer_hits=' .. tostring(timer_hits))
assert(#order == 3, 'order=' .. table.concat(order, ','))
assert(async_got == 'ping:42', 'async_got=' .. tostring(async_got))
assert(tcp_echo == 'hello-tcp', 'tcp_echo=' .. tostring(tcp_echo))
assert(udp_got == 'hello-udp@127.0.0.1', 'udp_got=' .. tostring(udp_got))
assert(dns_async == '127.0.0.1', 'dns_async=' .. tostring(dns_async))
assert(work_got == '42:ok', 'work_got=' .. tostring(work_got))
"#,
    );
}

#[test]
fn f1_dns_sync_async_hints_and_errors_match_c_luv() {
    use super::dns::UvGetNameInfo;
    use crate::runtime_rs::uv::luv_req::UvGetAddrInfo;
    use core::mem::{offset_of, size_of};

    assert_eq!(size_of::<UvGetAddrInfo>(), 160);
    assert_eq!(offset_of!(UvGetAddrInfo, addrinfo), 144);
    assert_eq!(size_of::<UvGetNameInfo>(), 1320);
    assert_eq!(offset_of!(UvGetNameInfo, host), 252);
    assert_eq!(offset_of!(UvGetNameInfo, service), 1277);

    let vm = new_uv_vm();
    eval_lua(
        &vm,
        br#"
-- Sync getaddrinfo with numeric/string hints, protocol, boolean flags, and port omission
local r1 = assert(uv.getaddrinfo('127.0.0.1', nil, {
  family = uv.constants.AF_INET,
  socktype = uv.constants.SOCK_STREAM,
  protocol = 'tcp',
  numerichost = true,
  numericserv = true,
  canonname = true,
  addrconfig = false,
  v4mapped = false,
  all = false,
  passive = false,
}))
assert(#r1 >= 1)
assert(r1[1].addr == '127.0.0.1')
assert(r1[1].family == 'inet')
assert(r1[1].socktype == 'stream')
assert(r1[1].protocol == 'tcp')
assert(r1[1].port == nil, 'port should be nil when 0')

-- Sync getaddrinfo with port set
local r2 = assert(uv.getaddrinfo('127.0.0.1', '80', {
  family = 'inet',
  socktype = 'stream',
  protocol = uv.constants.IPPROTO_TCP,
  numerichost = true,
  numericserv = true,
}))
assert(r2[1].port == 80)

-- Sync getaddrinfo invalid host must return real libuv EAI_NONAME (not generic EAI_FAIL)
local bad, err_msg, err_name = uv.getaddrinfo('not-an-ip', nil, { numerichost = true })
assert(bad == nil and err_name == 'EAI_NONAME', 'got ' .. tostring(err_name) .. ' / ' .. tostring(err_msg))

-- Sync getnameinfo returns (host, service) directly from libuv without double-call
local host, serv = assert(uv.getnameinfo({ ip = '127.0.0.1', port = 80 }))
assert(type(host) == 'string' and #host > 0)
assert(type(serv) == 'string' and #serv > 0)

-- Sync getnameinfo with port-only (defaults ip to 0.0.0.0) and family override
local h2, s2 = assert(uv.getnameinfo({ port = 80, family = 'inet' }))
assert(type(h2) == 'string' and type(s2) == 'string')

-- Async getnameinfo returns (nil, host, service)
local ah, as = nil, nil
assert(uv.getnameinfo({ ip = '127.0.0.1', port = 80 }, function(err, h, s)
  assert(not err, tostring(err))
  ah, as = h, s
end))
assert(uv.run('default') == false)
assert(ah == host and as == serv)
"#,
    );
}

#[test]
fn f1_thread_args_userdata_options_and_notify_lifetime() {
    let vm = new_uv_vm();
    eval_lua(
        &vm,
        br#"
-- 1. Exact C luv unsupported arg error format (matching upstream thread_spec.lua)
local ok, err = pcall(function()
  uv.new_thread(function() end, function() end)
end)
assert(not ok and tostring(err):find("Error: thread arg not support type 'function' at 1", 1, true), tostring(err))

local ok2, err2 = pcall(function()
  uv.new_thread(function() end, 1, 'a', {})
end)
assert(not ok2 and tostring(err2):find("Error: thread arg not support type 'table' at 3", 1, true), tostring(err2))

-- 2. C 9-argument cap (10th argument is dropped, matching LUV_THREAD_MAXNUM_ARG = 9)
local got_count = nil
local a9
a9 = assert(uv.new_async(function(a1, a2, a3, a4, a5, a6, a7, a8, a9_v, a10)
  got_count = (a9_v == 9 and a10 == nil) and 9 or -1
  a9:close()
end))
assert(a9:send(1, 2, 3, 4, 5, 6, 7, 8, 9, 10))
assert(uv.run('default') == false)
assert(got_count == 9, 'got_count=' .. tostring(got_count))

-- 3. Passing uv_sem userdata across threads and via async:send (shared pointer, no double-gc)
local sem = assert(uv.new_sem(0))
local t_sem = assert(uv.new_thread({ stack_size = 2 * 1024 * 1024 }, "local s = ...; assert(_THREAD == true); assert(s ~= nil)", sem))
assert(t_sem:join())
assert(sem:trywait() == false)

local ud_posted = false
local a_ud
a_ud = assert(uv.new_async(function(cloned_sem)
  cloned_sem:post()
  ud_posted = true
  a_ud:close()
end))
assert(a_ud:send(sem))
assert(uv.run('default') == false)
assert(ud_posted == true)
assert(sem:trywait() == true)
collectgarbage('collect')
-- Parent sem must still be alive after cloned_sem was GC'd with stripped metatable
sem:post()
assert(sem:trywait() == true)

-- 4. Unjoined thread stays rooted via notify handle and drains cleanly on uv.run()
assert(uv.new_thread({ stack_size = 1024 * 1024 }, function(x, y)
  local _ = x + y
end, 10, 20))
collectgarbage('collect')
assert(uv.run('default') == false)

-- 5. Invalid stack_size option raises Lua argerror
local ok3, err3 = pcall(function()
  uv.new_thread({ stack_size = 'bad' }, function() end)
end)
assert(not ok3 and tostring(err3):find('stack_size option must be a number if set', 1, true), tostring(err3))

-- 6. luv 1.52.1-0 tcp constructor invalid family
for _, bad_fam in ipairs({ 'not-a-family', false }) do
  local ok_t, err_t = pcall(uv.new_tcp, bad_fam)
  assert(not ok_t and type(err_t) == 'string', 'new_tcp should reject ' .. tostring(bad_fam))
end

-- 7. luv 1.52.1-0 thread join/detach behavior
local th1 = assert(uv.new_thread(function() end))
assert(th1:join() == true)
local rj1, ej1 = th1:join()
assert(rj1 == nil and type(ej1) == 'string')
assert(uv.run('default') == false)

local th2 = assert(uv.new_thread(function() end))
assert(th2:detach() == true)
local rj, ej = th2:join()
assert(rj == nil and type(ej) == 'string')
local rd, ed = th2:detach()
assert(rd == nil and type(ed) == 'string')
assert(uv.run('default') == false)

local th3 = assert(uv.new_thread(function() end))
assert(th3:detach() == true)
assert(uv.run('default') == false)

-- 8. luv 1.52.1-0 timer start after close does not unref another handle
local owner = assert(uv.new_timer())
local closed = assert(uv.new_timer())
assert(closed:start(1000, 0, function() end))
closed:close()
assert(uv.run('default') == false)
local owner_fired = false
assert(owner:start(0, 0, function()
  owner_fired = true
  owner:close()
end))
local cret, cerr = closed:start(0, 0, function()
  error('callback of closed timer was called')
end)
assert(cret == nil and cerr:match('^EINVAL'), tostring(cerr))
assert(uv.run('default') == false)
assert(owner_fired == true, 'owner callback must fire without being unreffed by closed:start')
"#,
    );
}

#[test]
fn f1_constants_and_errno_have_expected_counts() {
    let vm = new_uv_vm();
    eval_lua(
        &vm,
        br#"
local c_count = 0
for _ in pairs(uv.constants) do c_count = c_count + 1 end
assert(c_count >= 75, 'constants count=' .. tostring(c_count))
local e_count = 0
for k, v in pairs(uv.errno) do
  assert(type(k) == 'string' and type(v) == 'number' and v < 0, k .. '=' .. tostring(v))
  e_count = e_count + 1
end
assert(e_count >= 80, 'errno count=' .. tostring(e_count))
"#,
    );
}

#[test]
fn f1_released_thread_id_returns_esrch_without_fault() {
    let vm = new_uv_vm();
    eval_lua(
        &vm,
        br#"
local function released(th, label)
  for _, m in ipairs({ 'join', 'detach', 'getpriority' }) do
    local r, msg, name = th[m](th)
    assert(r == nil and name == 'ESRCH' and msg:match('^ESRCH: '), label .. ':' .. m .. ' -> ' .. tostring(msg))
  end
  local r1, _, n1 = th:setpriority(0)
  assert(r1 == nil and n1 == 'ESRCH', label .. ':setpriority')
  local r2, _, n2 = th:getaffinity()
  assert(r2 == nil and n2 == 'ESRCH', label .. ':getaffinity')
  local r3, _, n3 = th:setaffinity({ true })
  assert(r3 == nil and n3 == 'ESRCH', label .. ':setaffinity')
  assert(tostring(th):find('uv_thread_t', 1, true), label .. ':tostring')
  assert(th == th, label .. ':eq')
end

-- join twice
local a = assert(uv.new_thread(function() end))
assert(a:join() == true)
released(a, 'join+join')

-- detach then join, detach twice
local b = assert(uv.new_thread(function() end))
assert(b:detach() == true)
released(b, 'detach+*')
assert(uv.run('default') == false)

-- unjoined thread is joined by its exit notification, then user calls must not reuse the ID
local c = assert(uv.new_thread(function() end))
assert(uv.run('default') == false)
released(c, 'auto-joined')

-- module-level aliases take the same guard
local d = assert(uv.new_thread(function() end))
assert(uv.thread_join(d) == true)
local r, _, n = uv.thread_join(d)
assert(r == nil and n == 'ESRCH', 'uv.thread_join twice')
r, _, n = uv.thread_detach(d)
assert(r == nil and n == 'ESRCH', 'uv.thread_detach after join')
collectgarbage('collect')
"#,
    );
}

#[test]
fn worker_vm_closed_on_parent_thread_drains_live_handles_without_ctx_panic() {
    let vm = new_uv_vm();
    eval_lua(
        &vm,
        br#"
-- Regression for cross-thread WorkerPool::drop closing a worker VM with an active handle.
local t = assert(uv.new_thread(function()
  local luv = require('luv')
  local w = assert(luv.new_work(function()
    local wuv = require('luv')
    local timer = assert(wuv.new_timer())
    timer:start(10000, 0, function() end)
  end, function() end))
  assert(w:queue())
  assert(luv.run('default') == false)
end))
assert(t:join() == true)
assert(uv.run('default') == false)
"#,
    );
}

#[test]
fn thread_self_detach_succeeds_and_clears_tid_while_self_join_returns_edeadlk() {
    let vm = new_uv_vm();
    eval_lua(
        &vm,
        br#"
local me = assert(uv.thread_self())
local rj, _, nj = me:join()
assert(rj == nil and nj == 'EDEADLK', 'self join: ' .. tostring(nj))
assert(me:detach() == true)
local rd2, _, nd2 = me:detach()
assert(rd2 == nil and nd2 == 'ESRCH', 'second self detach: ' .. tostring(nd2))
local rj2, _, nj2 = me:join()
assert(rj2 == nil and nj2 == 'ESRCH', 'join after self detach: ' .. tostring(nj2))

local t = assert(uv.new_thread(function()
  local luv = require('luv')
  local self_t = assert(luv.thread_self())
  local r, _, n = self_t:join()
  assert(r == nil and n == 'EDEADLK', 'worker self join: ' .. tostring(n))
  assert(self_t:detach() == true)
  local r2, _, n2 = self_t:detach()
  assert(r2 == nil and n2 == 'ESRCH', 'worker second self detach: ' .. tostring(n2))
end))
assert(t:join() == true)
assert(uv.run('default') == false)
"#,
    );
}

fn run_thread_oom_case(chunk: &'static [u8]) {
    std::thread::spawn(move || {
        let vm = new_uv_vm();
        let lua = vm.stack();
        super::hooks::set_callback(
            lua,
            Some(crate::lua::executor::reovim_lua_thread_callback_call),
        );
        super::hooks::set_thread(lua, Some(crate::lua::executor::reovim_lua_thread_call));

        assert_eq!(lua.load_buffer(chunk, c"=oom_thread"), 0);
        let rc = crate::lua::executor::reovim_lua_thread_call(lua, 0, 0, 0);
        assert_eq!(rc, -crate::lua::executor_retired::LUA_ERRMEM);
        assert!(
            !super::is_thread_ended(),
            "thread-ended flag must be cleared on thread exit"
        );

        lua.get_field(LUA_GLOBALSINDEX, c"after_run");
        assert!(
            !lua.to_bool(-1),
            "code after uv.run() must not execute once a callback hits LUA_ERRMEM"
        );
        lua.pop(1);

        lua.get_field(LUA_GLOBALSINDEX, c"later_cb");
        assert!(
            !lua.to_bool(-1),
            "later loop callbacks must not execute once a callback hits LUA_ERRMEM"
        );
        lua.pop(1);
    })
    .join()
    .expect("worker thread panicked");
}

#[test]
fn thread_callback_oom_stops_thread_even_across_pcall_and_xpcall() {
    run_thread_oom_case(
        br#"
after_run = false
later_cb = false
local t1 = assert(uv.new_timer())
local t2 = assert(uv.new_timer())
t1:start(1, 0, function()
  local _ = ('x'):rep(2^31)
end)
t2:start(1, 0, function()
  later_cb = true
end)
uv.run()
after_run = true
"#,
    );

    run_thread_oom_case(
        br#"
after_run = false
later_cb = false
local t1 = assert(uv.new_timer())
t1:start(1, 0, function()
  local _ = ('x'):rep(2^31)
end)
pcall(uv.run)
after_run = true
"#,
    );

    run_thread_oom_case(
        br#"
after_run = false
later_cb = false
local t1 = assert(uv.new_timer())
t1:start(1, 0, function()
  local _ = ('x'):rep(2^31)
end)
pcall(function()
  pcall(uv.run)
  after_run = true
end)
after_run = true
"#,
    );

    run_thread_oom_case(
        br#"
after_run = false
later_cb = false
local t1 = assert(uv.new_timer())
t1:start(1, 0, function()
  local _ = ('x'):rep(2^31)
end)
xpcall(uv.run, function()
  after_run = true
end)
after_run = true
"#,
    );
}
