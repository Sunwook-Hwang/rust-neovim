local ffi = require('ffi')
ffi.cdef[[
char *os_getenv(const char *);
char *os_getenv_buf(const char *, char *, size_t);
char *os_getenv_noalloc(const char *);
bool os_env_exists(const char *, bool);
int os_setenv(const char *, const char *, int);
int os_unsetenv(const char *);
void vim_setenv_ext(const char *, const char *);
void vim_unsetenv_ext(const char *);
void restore_env_var(const char *, char *, bool);
void env_init(void);
extern bool didset_vim;
extern bool didset_vimruntime;
extern bool nvim_testing;
void xfree(void *);
]]
local C = ffi.C
local rows = {}
local key = 'REOVIM_ENV_ACCESS_PROBE'
local function record(...)
  rows[#rows + 1] = { ... }
end
local function value(p)
  if p == nil then return false end
  local bytes = ffi.string(p)
  return { #bytes, vim.fn.sha256(bytes) }
end
local function read(name)
  local owned = C.os_getenv(name)
  record('read', value(owned), value(C.os_getenv_noalloc(name)),
         C.os_env_exists(name, false), C.os_env_exists(name, true))
  C.xfree(owned)
end
local function read_into(cap)
  local buf = ffi.new('char[?]', cap + 1)
  ffi.fill(buf, cap + 1, 65)
  local result = C.os_getenv_buf(key, buf, cap)
  assert(result == nil or result == ffi.cast('char *', buf))
  assert(buf[cap] == 65)
  record('buffer', cap, value(result), vim.fn.sha256(ffi.string(buf, cap)))
end

C.os_unsetenv(key)
read('')
read(key)
read_into(3)
record('empty names', C.os_setenv('', 'v', 1), C.os_unsetenv(''))
for _, text in ipairs({ '', '1', '23', string.rep('a', 63), string.rep('b', 64),
                        string.rep('c', 65), string.rep('ü', 2500) .. '=end' }) do
  record('set', #text, C.os_setenv(key, text, 1))
  read(key)
  local owned = C.os_getenv(key)
  for _, cap in ipairs({ 1, 2, 3, 63, 64, 65, #text + 1, #text + 2 }) do read_into(cap) end
  record('no overwrite', C.os_setenv(key, 'replacement', 0), value(C.os_getenv_noalloc(key)))
  record('unset', C.os_unsetenv(key), C.os_unsetenv(key))
  record('owned after unset', value(owned))
  C.xfree(owned)
  record('create without overwrite', C.os_setenv(key, 'initial', 0), value(C.os_getenv_noalloc(key)))
end
C.os_setenv(key, 'a', 1)
read_into(0)
C.os_unsetenv(key)

for _, name in ipairs({ 'unrelated', 'vim', 'VimRuntime' }) do
  C.didset_vim, C.didset_vimruntime = true, true
  C.vim_setenv_ext(name, 'x')
  record('set side effects', name, C.didset_vim, C.didset_vimruntime)
  C.didset_vim, C.didset_vimruntime = true, true
  C.vim_unsetenv_ext(name)
  record('unset side effects', name, C.didset_vim, C.didset_vimruntime)
end
local home = vim.env.HOME
C.vim_setenv_ext('HOME', '/reovim-env-probe')
record('home set', vim.fn.expand('~'))
C.vim_unsetenv_ext('HOME')
record('home unset', vim.fn.expand('~'))
if home then C.vim_setenv_ext('HOME', home) end
for _, v in ipairs({ false, '', '1' }) do
  if v then C.os_setenv('NVIM_TEST', v, 1) else C.os_unsetenv('NVIM_TEST') end
  C.env_init()
  record('test mode', C.nvim_testing)
end

if ffi.os == 'Windows' then
  C.os_setenv(key, 'owned', 1)
  local owned = C.os_getenv(key)
  C.os_setenv(key, 'new', 1)
  C.restore_env_var(key, owned, true)
  read(key)
  C.restore_env_var(key, nil, false)
  read(key)
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
