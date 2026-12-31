local ffi = require('ffi')
ffi.cdef[[
size_t os_get_fullenv_size(void);
void os_copy_fullenv(char **, size_t);
void os_free_fullenv(char **);
char *os_getenvname_at_index(size_t);
const void *vim_env_iter(char, const char *, const void *, const char **, size_t *);
const void *vim_env_iter_rev(char, const char *, const void *, const char **, size_t *);
void *xcalloc(size_t, size_t);
void xfree(void *);
]]
local C = ffi.C
local rows = {}
local function record(label, value)
  rows[#rows + 1] = { label, value }
end

local prefix = 'REOVIM_ENV_PROBE_'
local longname = prefix .. string.rep('Q', 300)
vim.env[prefix .. 'FIELD'] = 'v=é=='
vim.env[prefix .. 'EMPTY'] = ''
vim.env[longname] = 'long name'
local count = tonumber(C.os_get_fullenv_size())
assert(count > 1)
C.os_free_fullenv(nil)

local function snapshot(limit)
  local array = ffi.cast('char **', C.xcalloc(limit + 1, ffi.sizeof('char *')))
  C.os_copy_fullenv(array, limit)
  return array
end
for _, limit in ipairs({ 0, 1, count - 1, count, count + 1 }) do
  local array = snapshot(limit)
  local copied = math.min(limit, count)
  assert(array[copied] == nil)
  for i = 0, copied - 1 do
    local item = ffi.string(array[i])
    local name = C.os_getenvname_at_index(i)
    assert(name ~= nil)
    local separator = assert(item:find('=', item:sub(1, 1) == '=' and 2 or 1, true))
    assert(ffi.string(name) == item:sub(1, separator - 1))
    C.xfree(name)
  end
  C.os_free_fullenv(array)
  record('copied entries', { copied == 0, copied == count, limit - copied })
end
assert(C.os_getenvname_at_index(count) == nil)
assert(C.os_getenvname_at_index(count + 20) == nil)
local frozen = snapshot(count)
vim.env[prefix .. 'FIELD'] = 'changed'
local found
for i = 0, count - 1 do
  if ffi.string(frozen[i]) == prefix .. 'FIELD=v=é==' then found = true end
end
assert(found)
C.os_free_fullenv(frozen)
local env = vim.fn.environ()
record('updated value', env[prefix .. 'FIELD'])
record('empty value', env[prefix .. 'EMPTY'] or false)
record('long name', env[longname])
record('environment name completion', vim.fn.getcompletion(prefix, 'environment'))

for _, pair in ipairs({
  { ':', '' }, { ':', ':' }, { ':', '::' }, { ':', ':foo::bar:' },
  { ':', 'é:中' }, { ';', 'x::y' }, { ';', ';C:\\abc;;D:\\b;' },
  { string.char(0xff), 'a' .. string.char(0xff) .. 'b' },
}) do
  local delim, value = pair[1]:byte(), pair[2]
  local buf = ffi.new('char[?]', #value + 1, value)
  for _, iterate in ipairs({ C.vim_env_iter, C.vim_env_iter_rev }) do
    local dir, len = ffi.new('const char *[1]'), ffi.new('size_t[1]')
    local cookie, fields = nil, {}
    repeat
      cookie = iterate(delim, buf, cookie, dir, len)
      fields[#fields + 1] = { tonumber(dir[0] - ffi.cast('const char *', buf)), tonumber(len[0]) }
      assert(#fields <= #value + 1)
    until cookie == nil
    record('field positions', fields)
  end
end

vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
