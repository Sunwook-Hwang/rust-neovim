local ffi = require('ffi')
ffi.cdef[[
void *os_get_acl(const char *);
void os_set_acl(const char *, void *);
void os_free_acl(void *);
void os_copy_xattr(const char *, const char *);
]]
local C, uv = ffi.C, vim.uv
local rows = {}
local function record(...) rows[#rows + 1] = { ... } end
local root = vim.fn.tempname()
assert(uv.fs_mkdir(root, 448))
local original, copy = root .. '/original', root .. '/copy'
assert(vim.fn.writefile({ 'source' }, original) == 0)
assert(vim.fn.writefile({ 'other' }, copy) == 0)
local dummy = ffi.new('char[1]', 42)
for _, path in ipairs({ false, original, root .. '/absent' }) do
  local name = path or nil
  record('ACL lookup', C.os_get_acl(name) == nil)
  C.os_set_acl(name, nil)
  C.os_set_acl(name, dummy)
end
C.os_free_acl(nil)
C.os_free_acl(dummy)
record('ACL ownership', dummy[0], vim.fn.readfile(original), vim.fn.readfile(copy))
if pcall(function() return C.os_copy_xattr end) then
  local darwin = ffi.os == 'OSX'
  if darwin then
    ffi.cdef[[
    int setxattr(const char *, const char *, const void *, size_t, unsigned int, int);
    intptr_t getxattr(const char *, const char *, void *, size_t, unsigned int, int);
    ]]
  else
    ffi.cdef[[
    int setxattr(const char *, const char *, const void *, size_t, int);
    intptr_t getxattr(const char *, const char *, void *, size_t);
    ]]
  end
  local function set(path, key, value)
    if darwin then return C.setxattr(path, key, value, #value, 0, 0) end
    return C.setxattr(path, key, value, #value, 0)
  end
  local function get(path, key)
    local buf = ffi.new('char[4096]')
    local n
    if darwin then n = C.getxattr(path, key, buf, 4096, 0, 0)
    else n = C.getxattr(path, key, buf, 4096) end
    if n < 0 then return false end
    return vim.fn.sha256(ffi.string(buf, n))
  end
  C.os_copy_xattr(nil, copy)
  C.os_copy_xattr(root .. '/absent', copy)
  C.os_copy_xattr(original, copy)
  record('initial attributes', get(copy, 'user.reovim'))
  local values = {
    { 'user.reovim.empty', '' }, { 'user.reovim', 'abc\0d' },
    { 'user.reovim.longer', string.rep('0123456789', 300) },
  }
  for _, v in ipairs(values) do assert(set(original, v[1], v[2]) == 0) end
  assert(set(copy, 'user.reovim', 'old') == 0)
  assert(set(copy, 'user.reovim.extra', 'keep') == 0)
  C.os_copy_xattr(original, copy)
  for _, v in ipairs(values) do
    local result = get(copy, v[1])
    assert(result == vim.fn.sha256(v[2]))
    record('copied', v[1], result)
  end
  record('destination extra', get(copy, 'user.reovim.extra'))
end
assert(vim.fn.delete(root, 'rf') == 0)
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
