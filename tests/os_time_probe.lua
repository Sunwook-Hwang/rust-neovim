local ffi = require('ffi')
ffi.cdef[[
uint64_t os_hrtime(void);
int64_t os_realtime(void);
uint64_t os_now(void);
uint64_t os_time(void);
void os_delay(uint64_t, bool);
void os_sleep(uint64_t);
void *os_localtime_r(const int64_t *, void *);
void *os_localtime(void *);
char *os_ctime_r(const int64_t *, char *, size_t, bool);
char *os_ctime(char *, size_t, bool);
char *os_strptime(const char *, const char *, void *);
size_t strftime(char *, size_t, const char *, const void *);
extern bool got_int;
]]
local C, rows = ffi.C, {}
local function record(...) rows[#rows + 1] = { ... } end
local x = vim.uv.hrtime()
local hr = C.os_hrtime()
record('monotonic clock', hr >= x, hr <= vim.uv.hrtime())
record('cached time', C.os_now() == vim.uv.now())
local before = os.time()
local realtime = tonumber(C.os_realtime()) / 1e9
record('epoch', os.time() + 1 >= realtime, realtime >= before)
local epoch = C.os_time()
record('seconds', epoch >= before, epoch <= os.time())
local clock = ffi.new('int64_t[1]')
local tm = ffi.new('intptr_t[32]')
local out = ffi.new('char[128]')
local function fields()
  local n = C.strftime(out, 128, '%Y-%m-%d %H:%M:%S %w %j', tm)
  return ffi.string(out, n)
end
local saved_timezone = vim.env.TZ
for _, zone in ipairs({ 'UTC0', 'GMT+1', 'GMT+2', 'UTC0', 'EST5EDT,M3.2.0,M11.1.0' }) do
  vim.env.TZ = zone
  for _, when in ipairs({ 0, 86400, 1484653763, 1710053999, 2147483647, 2208988800 }) do
    clock[0] = when
    local localtime = C.os_localtime_r(clock, tm)
    record('calendar', zone, when, localtime ~= nil, localtime ~= nil and fields() or false)
    for _, capacity in ipairs({ 2, 9, 25, 26, 27, 128 }) do
      for _, newline in ipairs({ false, true }) do
        ffi.fill(out, 128, 81)
        assert(C.os_ctime_r(clock, out, capacity, newline) == out)
        record('ctime', capacity, newline, ffi.string(out), capacity == 128 or out[capacity] == 81)
      end
    end
  end
end
for _, newline in ipairs({ false, true }) do
  out[0] = newline and 0 or 81
  C.os_ctime_r(clock, out, 1, newline)
  record('one-byte output', newline, out[0])
end
local a = tonumber(C.os_time())
local ok = C.os_localtime(tm)
local nowfields = ok ~= nil and fields()
local b = tonumber(C.os_time())
clock[0] = a
C.os_localtime_r(clock, tm)
local matches = nowfields == fields()
clock[0] = b
C.os_localtime_r(clock, tm)
record('localtime now', ok ~= nil, matches or nowfields == fields())
local first = tonumber(C.os_time())
C.os_ctime(out, 128, true)
local current = ffi.string(out)
local last = tonumber(C.os_time())
clock[0] = first
C.os_ctime_r(clock, out, 128, true)
matches = ffi.string(out) == current
clock[0] = last
C.os_ctime_r(clock, out, 128, true)
record('ctime now', matches or ffi.string(out) == current)
for _, case in ipairs({ { '2017-01-17 11:49:23abc', '%Y-%m-%d %H:%M:%S' },
                        { '2024-W', '%Y' }, { 'bad', '%Y' }, { '', '%Y' }, { '42!', '%S' } }) do
  ffi.fill(tm, ffi.sizeof(tm), 0)
  local tail = C.os_strptime(case[1], case[2], tm)
  record('parse', case[1], tail ~= nil and ffi.string(tail) or false, tail ~= nil and fields() or false)
end
vim.env.TZ = saved_timezone
local interrupted = C.got_int
C.got_int = true
C.os_delay(2^32, true)
C.got_int = false
for _, ms in ipairs({ 0, 1, 3 }) do
  local start = C.os_hrtime()
  C.os_sleep(ms)
  record('sleep', ms, tonumber(C.os_hrtime() - start) >= ms * 750000)
  start = C.os_hrtime()
  C.os_delay(ms, true)
  record('event loop delay', ms, tonumber(C.os_hrtime() - start) >= ms * 750000)
end
C.os_delay(0, false)
C.got_int = interrupted
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
