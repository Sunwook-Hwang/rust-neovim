local ffi = require('ffi')
ffi.cdef[[
const char *os_homedir(void);
void init_homedir(void);
size_t home_replace(const void *, const char *, char *, size_t, bool);
char *home_replace_save(void *, const char *);
void *buflist_findnr(int);
void xfree(void *);
]]
local C = ffi.C
local rows = {}
local buf = C.buflist_findnr(vim.api.nvim_get_current_buf())
local scratch = assert(vim.env.REOVIM_HOME_PROBE_DIR or vim.fn.getcwd())
local function normalized(s)
  if s:sub(1, #scratch) == scratch then return '<cwd>' .. s:sub(#scratch + 1) end
  return s
end
local function hex(s)
  return (s:gsub('.', function(c) return string.format('%02x', c:byte()) end))
end
local function read(src, help, one)
  local target = help and buf or nil
  local values = {}
  for _, cap in ipairs({ 0, 1, 2, 3, 4, 8, 16, 100 }) do
    local out = ffi.new('char[?]', cap + 2)
    ffi.fill(out, cap + 2, 61)
    local len = tonumber(C.home_replace(target, src, out, cap, one))
    -- With zero capacity the help-buffer branch reports the full source tail length.
    if cap > 0 or not help or src == nil then
      assert(out[len] == 0 and out[math.max(cap, 1)] == 61)
      values[#values + 1] = hex(ffi.string(out, len))
    else
      assert(out[0] == 61)
      values[#values + 1] = len
    end
  end
  local copy = C.home_replace_save(target, src)
  values[#values + 1] = hex(ffi.string(copy))
  C.xfree(copy)
  rows[#rows + 1] = values
end
vim.env.HOME = '/probehome'
rows[#rows + 1] = normalized(ffi.string(C.os_homedir()))
-- Alter the environment without refreshing the editor's cached home.
vim.uv.os_setenv('HOME', '/alt/home')
for _, help in ipairs({ false, true }) do
  vim.bo.buftype = help and 'help' or ''
  for _, one in ipairs({ false, true }) do
    read(nil, help, one)
    for _, text in ipairs({ '', 'a', '/probehome', '/probehome/ab', '/probehome2',
                            '/alt/home/', '/alt/home/a/b', '   /alt/home/b',
                            '/probehome,/alt/home /probehomeX, /alt/home/c',
                            '/probehome\t/alt/home', 'h/é/släsh', '/' }) do
      read(text, help, one)
    end
  end
end
vim.bo.buftype = ''
vim.uv.os_setenv('HOME', '~')
read('/probehome/x', false, false)
vim.uv.os_unsetenv('HOME')
C.init_homedir()
rows[#rows + 1] = normalized(ffi.string(C.os_homedir()))
vim.env.HOME = scratch
rows[#rows + 1] = normalized(ffi.string(C.os_homedir()))
if ffi.os ~= 'Windows' then
  local alias = vim.fn.tempname()
  assert(vim.uv.fs_symlink(scratch, alias))
  vim.env.HOME = alias
  rows[#rows + 1] = { ffi.string(C.os_homedir()) == vim.uv.fs_realpath(scratch),
    vim.fn.fnamemodify(alias .. '/test', ':~') == '~/test' }
  assert(vim.uv.fs_unlink(alias))
end
vim.env.HOME = scratch .. '/missing-dir'
rows[#rows + 1] = normalized(ffi.string(C.os_homedir()))
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
