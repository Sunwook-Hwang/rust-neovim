local ffi = require('ffi')
ffi.cdef[[
typedef struct { int len, maxlen, itemsize, growsize; void *data; } ProbeUsers;
int os_get_usernames(ProbeUsers *);
int os_get_username(char *, size_t);
char *os_get_userdir(const char *);
char *get_users(void *, int);
int match_user(const char *);
void ga_clear_strings(ProbeUsers *);
void xfree(void *);
void free_users(void);
]]
ffi.cdef('int os_get_uname(' .. (ffi.os == 'Windows' and 'unsigned char' or 'unsigned int') .. ', char *, size_t);')
local rows, C = {}, ffi.C
local function record(...) rows[#rows + 1] = { ... } end
local function digest(s) return vim.fn.sha256(s) end
local current = vim.uv.os_get_passwd().username
record('null list', C.os_get_usernames(nil))
for _, user in ipairs({ current, '', 'reovim-unknown-test-user' }) do
  vim.env.USER = user
  local list = ffi.new('ProbeUsers[1]')
  local status = C.os_get_usernames(list)
  local names = {}
  for idx = 0, list[0].len-1 do
    names[#names + 1] = ffi.string(ffi.cast('char **', list[0].data)[idx])
  end
  record('enumerate', status, #names, list[0].itemsize, list[0].growsize,
    digest(table.concat(names, '\0')))
  C.ga_clear_strings(list)
  record('released', list[0].len, list[0].data == nil)
end
vim.env.USER = current
local uid = vim.uv.os_get_passwd().uid or 0
for _, capacity in ipairs({ 0, 1, 2, 5, 100 }) do
  local out = ffi.new('char[128]')
  ffi.fill(out, 128, 81)
  record('current', capacity, C.os_get_username(out, capacity),
    digest(ffi.string(out, 128)))
  for _, id in ipairs({ uid, 0, 2342, 2147483647, 4294967295 }) do
    ffi.fill(out, 128, 81)
    record('uid', capacity, C.os_get_uname(id, out, capacity), digest(ffi.string(out, 128)))
  end
end
for _, name in ipairs({ false, '', current, 'root', 'nobody', 'reovim-unknown-test-user' }) do
  local home = C.os_get_userdir(name or nil)
  record('home', home ~= nil and digest(ffi.string(home)) or false)
  if home ~= nil then C.xfree(home) end
end
local completed = {}
for index = 0, 65536 do
  local ptr = C.get_users(nil, index)
  if ptr == nil then break end
  completed[#completed + 1] = ffi.string(ptr)
end
record('completion', #completed, digest(table.concat(completed, '\0')), C.get_users(nil, #completed + 5) == nil)
for _, value in ipairs({ '', current, current:sub(1, 1), 'root', 'roo', 'root-more', 'reovim-unknown-test-user' }) do
  record('match', C.match_user(value))
end
local got = vim.fn.getcompletion('~' .. current, 'user')
record('VimL completion', #got, digest(table.concat(got, '\0')))
if pcall(function() return C.free_users end) then
  C.free_users()
  record('EXITFREE clears completion', C.get_users(nil, 0) == nil, C.match_user('') == 0)
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
