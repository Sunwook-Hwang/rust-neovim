local ffi = require('ffi')
ffi.cdef[[uint64_t os_get_total_mem_kib(void); uint64_t uv_get_total_memory(void);]]
local bytes, kib = ffi.C.uv_get_total_memory(), ffi.C.os_get_total_mem_kib()
assert(kib == bytes / 1024ULL)
vim.fn.writefile({ vim.json.encode({ { 'total system memory in KiB', tonumber(kib) } }) },
  assert(vim.env.REOVIM_REPORT))
