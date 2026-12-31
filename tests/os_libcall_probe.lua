local ffi = require('ffi')
ffi.cdef[[
bool os_libcall(const char *, const char *, const char *, int, char **, int *);
void xfree(void *);
]]
local C, uv, rows = ffi.C, vim.uv, {}
local libs = ffi.os == 'OSX' and { 'libSystem.B.dylib' }
  or (ffi.os == 'Windows' and { 'msvcrt.dll' } or { 'libc.so.6', 'libc.so', '' })
local libc
for _, name in ipairs(libs) do
  local ok, value = pcall(vim.fn.libcallnr, name, 'atoi', '17')
  if ok and value == 17 then libc = name; break end
end
assert(libc ~= nil, 'system C library missing')
local function record(...) rows[#rows + 1] = { ... } end
vim.env.REOVIM_LIBCALL_VALUE = 'library return λ'
local function call(lib, name, text, number, want_string)
  local output = ffi.new('char *[1]')
  local n = ffi.new('int[1]', -12345)
  vim.v.errmsg = ''
  local ok = C.os_libcall(lib, name, text, number, want_string and output or nil, n)
  local value = tonumber(n[0])
  if want_string then
    value = false
    if output[0] ~= nil then value = ffi.string(output[0]); C.xfree(output[0]) end
  end
  record(ok, value, vim.v.errmsg:find('dlerror', 1, true) ~= nil)
end
call(nil, 'getenv', 'REOVIM_LIBCALL_VALUE', 0, true)
call(libc, nil, nil, 0, false)
call('neovim_missing_probe_library', 'toupper', nil, 97, false)
call(libc, 'neovim_missing_probe_symbol', nil, 97, false)
call(libc, 'getenv', 'REOVIM_LIBCALL_VALUE', 0, true)
call(libc, 'getenv', 'REOVIM_LIBCALL_MISSING', 0, true)
call(libc, 'atoi', '-2817', 0, false)
call(libc, 'toupper', nil, 97, false)
call(libc, 'strerror', nil, 0, true)
record('viml', vim.fn.libcall(libc, 'getenv', 'REOVIM_LIBCALL_VALUE'), vim.fn.libcallnr(libc, 'atoi', '17'))
if ffi.os ~= 'Windows' then
  local root = vim.fn.tempname()
  assert(uv.fs_mkdir(root, 448))
  local source, library = root .. '/fixture.c', root .. '/fixture.so'
  assert(vim.fn.writefile({
    '#include <stdint.h>',
    'const char *result(int n) {',
    '  if (n == 1 || n == -1 || n == 0) return (const char *)(intptr_t)n;',
    '  return "copied from library";',
    '}',
  }, source) == 0)
  local built = vim.system({ 'cc', '-shared', '-fPIC', source, '-o', library }, { text = true }):wait()
  assert(built.code == 0, built.stderr)
  for _, n in ipairs({ -1, 0, 1, 2 }) do call(library, 'result', nil, n, true) end
  assert(vim.fn.delete(root, 'rf') == 0)
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
