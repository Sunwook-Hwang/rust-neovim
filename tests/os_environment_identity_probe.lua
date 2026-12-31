local ffi = require('ffi')
ffi.cdef[[
int64_t os_get_pid(void);
void os_get_hostname(char *, size_t);
void os_hint_priority(void);
]]
local C = ffi.C
local rows = {}
local pid = tonumber(C.os_get_pid())
assert(pid == vim.uv.os_getpid() and pid == vim.fn.getpid())
rows[#rows + 1] = pid > 0
local native = ffi.new('char[4096]')
C.os_get_hostname(native, 4096)
local hostname = ffi.string(native)
for _, cap in ipairs({ 0, 1, 2, 3, #hostname, #hostname + 1, #hostname + 2, 4096 }) do
  local out = ffi.new('char[?]', cap + 1)
  ffi.fill(out, cap + 1, 65)
  C.os_get_hostname(out, cap)
  assert(out[cap] == 65)
  if cap ~= 0 then
    assert(ffi.string(out) == hostname:sub(1, cap - 1))
  end
  rows[#rows + 1] = { cap, tonumber(out[0]), vim.fn.sha256(ffi.string(out, cap)) }
end
assert(hostname == vim.fn.hostname())
if ffi.os == 'OSX' then
  ffi.cdef[[
  extern uint32_t mach_task_self_;
  int task_policy_set(uint32_t, int, int *, uint32_t);
  int task_policy_get(uint32_t, int, int *, uint32_t *, int *);
  ]]
  local role, count, defaults = ffi.new('int[1]'), ffi.new('uint32_t[1]', 1), ffi.new('int[1]')
  -- Reset only this short-lived editor to TASK_UNSPECIFIED, then reapply its application policy.
  local reset = C.task_policy_set(C.mach_task_self_, 1, role, 1)
  C.os_hint_priority()
  local got = C.task_policy_get(C.mach_task_self_, 1, role, count, defaults)
  if got == 0 then assert(role[0] == 7) end
  rows[#rows + 1] = { reset, got, role[0], count[0], defaults[0] }
else
  C.os_hint_priority()
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
