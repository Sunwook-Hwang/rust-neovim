local ffi = require('ffi')
ffi.cdef[[
char *vim_getenv(const char *);
void vim_get_prefix_from_exepath(char *);
bool os_setenv_append_path(const char *);
bool os_shell_is_cmdexe(const char *);
extern char *p_hf;
extern char *default_vim_dir;
extern char *default_vimruntime_dir;
extern bool didset_vim;
extern bool didset_vimruntime;
void xfree(void *);
]]
local C = ffi.C
local rows = {}
local cwd = vim.fn.getcwd()
local function normalize(s)
  if s and s:sub(1, #cwd) == cwd then return '<cwd>' .. s:sub(#cwd + 1) end
  return s or false
end
local function read(name)
  local p = C.vim_getenv(name)
  local value = p ~= nil and ffi.string(p) or nil
  C.xfree(p)
  rows[#rows + 1] = { name, normalize(value), C.didset_vim, C.didset_vimruntime }
end
local dir = cwd .. '/env-runtime-fixture'
vim.fn.mkdir(dir .. '/runtime/doc', 'p')
vim.fn.mkdir(dir .. '/runtimex/doc', 'p')
vim.fn.mkdir(dir .. '/docx', 'p')
local function reset()
  vim.uv.os_unsetenv('VIM')
  vim.uv.os_unsetenv('VIMRUNTIME')
  C.didset_vim, C.didset_vimruntime = false, false
end
local exe_name = ffi.new('char[65536]')
C.vim_get_prefix_from_exepath(exe_name)
local exe = ffi.string(exe_name)
local prefix = vim.fs.dirname(vim.fs.dirname(vim.v.progpath))
assert(exe:sub(1, #prefix) == prefix)
rows[#rows + 1] = { 'exe prefix suffix', exe:sub(#prefix + 1) }

local original_runtime = vim.env.VIMRUNTIME
local old_dir, old_runtime = C.default_vim_dir, C.default_vimruntime_dir
local function chars(s) return ffi.new('char[?]', #s + 1, s) end
local empty, default_dir, fixed = chars(''), chars(dir), chars(dir .. '/fixed')
C.default_vim_dir, C.default_vimruntime_dir = empty, empty
for _, tail in ipairs({ '/runtime/doc/help.txt', '/runtimex/doc/help.txt', '/docx/help.txt',
                         '/bogus/doc/help.txt', '/runtime/', '' }) do
  for _, name in ipairs({ 'VIM', 'VIMRUNTIME' }) do
    reset()
    vim.o.helpfile = dir .. tail
    read(name)
    read(name)
  end
end
local previous_help, unresolved_help = C.p_hf, chars('$UNRESOLVED_HF/doc/help.txt')
C.p_hf = unresolved_help
reset()
read('VIM')
read('VIMRUNTIME')
C.p_hf = previous_help
vim.o.helpfile = dir .. '/missing/help'
for _, vimdir in ipairs({ dir, dir .. '/missing', '' }) do
  reset()
  vim.uv.os_setenv('VIM', vimdir)
  read('VIMRUNTIME')
end
for _, runtime in ipairs({ empty, fixed }) do
  reset()
  C.default_vim_dir, C.default_vimruntime_dir = default_dir, runtime
  read('VIM')
  read('VIMRUNTIME')
end
reset()
vim.uv.os_setenv('VIMRUNTIME', 'explicit')
read('VIMRUNTIME')
read('vimruntime')
read('REOVIM_MISSING_RUNTIME_VAR')
C.default_vim_dir, C.default_vimruntime_dir = old_dir, old_runtime
vim.env.VIMRUNTIME = original_runtime

local sep = ffi.os == 'Windows' and ';' or ':'
for _, old in ipairs({ false, '', 'a', 'a' .. sep, 'a' .. sep .. sep }) do
  if old then vim.uv.os_setenv('PATH', old) else vim.uv.os_unsetenv('PATH') end
  rows[#rows + 1] = { 'append', C.os_setenv_append_path(dir .. '/工具'),
                        (vim.env.PATH:gsub(cwd:gsub('([^%w])', '%%%1'), '<cwd>')) }
end
for _, sh in ipairs({ '', 'CMD', 'cMd.ExE', '/f/CmD.exe', ' cmd.exe ', '/f/cmd',
                        '$COMSPEC', '$Comspec', 'powershell' }) do
  for _, cmd in ipairs({ false, 'cmd.exe', '/f/CmD.exe', '/f/not-cmd' }) do
    vim.env.COMSPEC = cmd or nil
    rows[#rows + 1] = { 'shell', sh, cmd, C.os_shell_is_cmdexe(sh) }
  end
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
