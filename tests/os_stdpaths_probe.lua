local ffi = require('ffi')
ffi.cdef[[
const char *get_appname(bool);
bool appname_is_valid(void);
char *stdpaths_get_xdg_var(int);
char *get_xdg_home(int);
char *stdpaths_user_cache_subpath(const char *);
char *stdpaths_user_conf_subpath(const char *);
char *stdpaths_user_data_subpath(const char *);
char *stdpaths_user_state_subpath(const char *, size_t, bool);
char *vim_gettempdir(void);
int uv_os_setenv(const char *, const char *);
int uv_os_unsetenv(const char *);
void xfree(void *);
]]
local C = ffi.C
local report = vim.env.REOVIM_REPORT
local rows = {}
local function record(...) rows[#rows + 1] = { ... } end
local function env(key, value)
  if value == false then assert(C.uv_os_unsetenv(key) == 0)
  else assert(C.uv_os_setenv(key, value) == 0) end
end
local names = { 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_CACHE_HOME', 'XDG_STATE_HOME',
                'XDG_RUNTIME_DIR', 'XDG_CONFIG_DIRS', 'XDG_DATA_DIRS' }
local sep = ffi.os == 'Windows' and ';' or ':'
local temp = ffi.string(C.vim_gettempdir()):sub(1, -2)
local function take(ptr)
  if ptr == nil then return false end
  local value = ffi.string(ptr)
  C.xfree(ptr)
  if temp ~= '' and value:sub(1, #temp) == temp then value = '<temp>' .. value:sub(#temp + 1) end
  -- State paths can truncate a multibyte character when trailing separators are requested.
  return (value:gsub('.', function(c) return ('%02x'):format(c:byte()) end))
end
for _, name in ipairs({ false, '', 'nvim', 'relative/abc', 'one\\two/three', 'ñ.測試', '/',
  '.', '..', '\\', '/abs', '~tilde', '../start', 'end/..', 'part/..suffix', 'end..',
  'dot../dir', 'part\\..foo', 'x..\\y', 'C:/one', '//two', string.rep('a', 200) }) do
  env('NVIM_APPNAME', name)
  record('name', name, ffi.string(C.get_appname(false)), ffi.string(C.get_appname(true)), C.appname_is_valid())
end
env('NVIM_APPNAME', 'relative/app')
for i, key in ipairs(names) do
  for _, value in ipairs({ false, '', '/a', '/a/', '$XDG/val', '~/.other',
    'a' .. sep .. 'a', sep .. 'a' .. sep .. sep .. 'b' .. sep .. 'a' .. sep,
    'a' .. sep .. 'A' .. sep .. 'a/', sep .. sep }) do
    env(key, value)
    for _, ignorecase in ipairs({ false, true }) do
      vim.o.fileignorecase = ignorecase
      record(key, value, ignorecase, take(C.stdpaths_get_xdg_var(i - 1)), take(C.get_xdg_home(i - 1)))
    end
  end
end
for _, key in ipairs(names) do env(key, '/base') end
for _, val in ipairs({ 'nvim', 'a/b', 'one,app' }) do
  env('NVIM_APPNAME', val)
  for _, part in ipairs({ '', 'test', 'a/b', ',foo', 'one,two,,three,', '\\,x', 'λ,文' }) do
    record('subpaths', val, part, take(C.stdpaths_user_cache_subpath(part)),
      take(C.stdpaths_user_conf_subpath(part)), take(C.stdpaths_user_data_subpath(part)))
    for _, trailing in ipairs({ 0, 1, 3 }) do
      for _, escape in ipairs({ false, true }) do
        record('state', val, part, trailing, escape, take(C.stdpaths_user_state_subpath(part, trailing, escape)))
      end
    end
  end
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(report))
