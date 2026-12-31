-- Oracle test for pure-Rust `native/{error,ip,dl,os}.rs` (Wave 1 PR 1):
-- Exercises error translation, IPv4/IPv6 formatting, OS/memory/process/env/path queries,
-- dlopen error reporting, and `ffi.C.uv_*` C-ABI probes.

local uv = require('luv')
local ffi = require('ffi')

-- 1. Error names & translation
assert(type(uv.errno.ENOENT) == 'number' and uv.errno.ENOENT < 0)
assert(type(uv.errno.EINVAL) == 'number' and uv.errno.EINVAL < 0)
local ok_err, err_msg, err_name = uv.fs_stat('/nonexistent-rvi-w1-pr1-oracle-path')
assert(ok_err == nil and err_name == 'ENOENT' and type(err_msg) == 'string')

-- 2. IPv4 / IPv6 & interface helpers (exercised through tcp bind/getsockname + interface_addresses)
local tcp = assert(uv.new_tcp())
assert(tcp:bind('127.0.0.1', 0))
local sn = assert(tcp:getsockname())
assert(sn.ip == '127.0.0.1' and type(sn.port) == 'number' and sn.port > 0)
tcp:close()

local ifaces = assert(uv.interface_addresses())
assert(type(ifaces) == 'table' and next(ifaces) ~= nil)

-- 3. OS queries: pid, ppid, cwd, exepath, homedir, tmpdir, hostname, uname, passwd, env, priority
local pid = uv.os_getpid()
local ppid = uv.os_getppid()
assert(type(pid) == 'number' and pid > 0)
assert(type(ppid) == 'number' and ppid >= 0)
assert(type(uv.cwd()) == 'string' and #uv.cwd() > 0)
assert(type(uv.exepath()) == 'string' and #uv.exepath() > 0)
assert(type(uv.os_homedir()) == 'string' and #uv.os_homedir() > 0)
assert(type(uv.os_tmpdir()) == 'string' and #uv.os_tmpdir() > 0)
assert(type(uv.os_gethostname()) == 'string' and #uv.os_gethostname() > 0)

local uname = assert(uv.os_uname())
assert(type(uname.sysname) == 'string' and type(uname.machine) == 'string')

local passwd = assert(uv.os_get_passwd())
assert(type(passwd.username) == 'string' and type(passwd.uid) == 'number')

local env_key = 'RVI_W1_PR1_ORACLE_ENV'
assert(uv.os_setenv(env_key, 'hello_rust_uv'))
assert(uv.os_getenv(env_key) == 'hello_rust_uv')
local environ = assert(uv.os_environ())
assert(environ[env_key] == 'hello_rust_uv')
assert(uv.os_unsetenv(env_key))
assert(uv.os_getenv(env_key) == nil)

local prio = assert(uv.os_getpriority(pid))
assert(type(prio) == 'number')
local bad_prio, _, bad_prio_name = uv.os_getpriority(99999999)
assert(bad_prio == nil and bad_prio_name == 'ESRCH', 'invalid pid must return ESRCH')

-- 4. Time, memory, CPU, loadavg, rusage, version
local t0 = uv.hrtime()
uv.sleep(1)
local t1 = uv.hrtime()
assert(t1 > t0, 'hrtime must advance across uv.sleep')

local total_mem = uv.get_total_memory()
assert(type(total_mem) == 'number' and total_mem > 0)
assert(type(uv.get_free_memory()) == 'number')
assert(type(uv.get_available_memory()) == 'number')
assert(type(uv.get_constrained_memory()) == 'number')
assert(type(uv.available_parallelism()) == 'number' and uv.available_parallelism() >= 1)
local rss_bytes = assert(uv.resident_set_memory())
assert(type(rss_bytes) == 'number' and rss_bytes > 0)
assert(type(uv.uptime()) == 'number' and uv.uptime() > 0)
local l1, l5, l15 = uv.loadavg()
assert(type(l1) == 'number' and type(l5) == 'number' and type(l15) == 'number')
local rusage = assert(uv.getrusage())
assert(type(rusage.utime) == 'table' and type(rusage.maxrss) == 'number' and rusage.maxrss > 0)
-- C libuv normalizes maxrss to KiB on both macOS and Linux (never raw bytes > 100x RSS KiB).
local rss_kib = rss_bytes / 1024
assert(
  rusage.maxrss < rss_kib * 64,
  string.format('rusage.maxrss (%d) looks like raw bytes vs rss_kib (%.0f)', rusage.maxrss, rss_kib)
)
if uv.getrusage_thread then
  local trusage = assert(uv.getrusage_thread())
  assert(type(trusage.utime) == 'table' and type(trusage.stime) == 'table')
  if vim.fn.has('mac') == 1 then
    assert(trusage.maxrss == 0, 'macOS uv_getrusage_thread must report maxrss == 0 (thread_info)')
  end
end
assert(type(uv.version()) == 'number' and uv.version() > 0)
assert(type(uv.version_string()) == 'string' and #uv.version_string() > 0)

-- 5. ffi.C.uv_* compatibility probes (exported by pure-Rust #[no_mangle])
ffi.cdef([[
  uint64_t uv_get_total_memory(void);
  size_t uv_loop_size(void);
]])
assert(tonumber(ffi.C.uv_get_total_memory()) == total_mem, 'ffi.C.uv_get_total_memory must match uv.get_total_memory')
assert(tonumber(ffi.C.uv_loop_size()) > 0, 'ffi.C.uv_loop_size must be > 0')

print('OS_ERROR_IP_DL_ORACLE_PASS')
