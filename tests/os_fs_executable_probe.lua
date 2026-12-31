local ffi = require('ffi')
ffi.cdef[[
bool os_can_exe(const char *, char **, bool);
int os_nodetype(const char *);
int os_chdir(const char *);
int mkfifo(const char *, unsigned int);
void xfree(void *);
]]
local C, uv = ffi.C, vim.uv
local rows = {}
local root = vim.fn.tempname()
assert(uv.fs_mkdir(root, 448))
root = assert(uv.fs_realpath(root))
local cwd, origpath = uv.cwd(), vim.env.PATH
local iswin = ffi.os == 'Windows'
local sep = iswin and ';' or ':'
local command = iswin and 'sample.exe' or 'sample'
local function path(s) return root .. '/' .. s end
for _, dir in ipairs({ 'one', 'two', 'empty' }) do assert(uv.fs_mkdir(path(dir), 448)) end
for _, entry in ipairs({ { command, 448 }, { 'one/' .. command, 448 }, { 'two/' .. command, 448 },
                          { 'two/plain', 384 } }) do
  local fd = assert(uv.fs_open(path(entry[1]), 'w', entry[2]))
  assert(uv.fs_close(fd))
end
if not iswin then
  assert(uv.fs_symlink('one/' .. command, path('link')))
  assert(C.mkfifo(path('fifo'), 384) == 0)
end
vim.o.verbosefile = path('verbose.log')
vim.o.verbose = 5
rows[#rows + 1] = { 'chdir', C.os_chdir(root), C.os_chdir(path('missing')), uv.cwd() == root }
vim.o.verbose = 0
vim.o.verbosefile = ''
local function lookup(name, search)
  local absolute = ffi.new('char *[1]')
  local ok = C.os_can_exe(name, absolute, search)
  assert(ok == C.os_can_exe(name, nil, search))
  local found = false
  if absolute[0] ~= nil then
    found = ffi.string(absolute[0])
    if found:sub(1, #root) == root then found = '<root>' .. found:sub(#root + 1) end
    C.xfree(absolute[0])
  end
  rows[#rows + 1] = { name, search, ok, found }
end
local function cases()
  for _, name in ipairs({ command, './' .. command, 'one/' .. command, 'plain',
                           'two/plain', 'one', 'link', 'missing', 'sample' }) do
    for _, search in ipairs({ false, true }) do lookup(name, search) end
  end
end
for _, searchpath in ipairs({ false, '', 'empty', 'one' .. sep .. 'two', 'two' .. sep .. 'one',
                              sep .. 'two', 'empty' .. sep, '.' }) do
  vim.env.PATH = searchpath or nil
  cases()
end
if iswin then
  for _, ext in ipairs({ '.exe;.cmd', '.;.cmd', '.CMD;.EXE', '' }) do
    vim.env.PATHEXT = ext
    cases()
  end
end
for _, name in ipairs({ command, 'two/plain', 'one', 'unavailable', 'fifo', 'link' }) do
  rows[#rows + 1] = { 'node', name, C.os_nodetype(name) }
end
if not iswin then rows[#rows + 1] = { 'null device', C.os_nodetype('/dev/null') } end
assert(C.os_chdir(cwd) == 0)
vim.env.PATH = origpath
vim.fn.delete(root, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
