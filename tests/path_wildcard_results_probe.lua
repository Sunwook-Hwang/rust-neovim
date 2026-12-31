local ffi = require('ffi')
ffi.cdef[[
typedef struct { int len, cap, itemsize, growsize; char **data; } PathList;
void addfile(PathList *, const char *, int);
void FreeWild(int, char **);
int gen_expand_wildcards(int, char **, int *, char ***, int);
]]
local C = ffi.C
local old, oldpath = vim.fn.getcwd(), vim.env.PATH
local temp = vim.fn.tempname()
vim.fn.mkdir(temp .. '/dir/sub', 'p')
vim.fn.mkdir(temp .. '/bin', 'p')
vim.api.nvim_set_current_dir(temp)
vim.fn.writefile({}, 'plain')
vim.fn.writefile({}, 'bin/tool')
assert(vim.uv.fs_chmod('bin/tool', 493))
vim.env.PATH = temp .. '/bin'
local names = { '', 'plain', 'dir', 'dir/', 'absent', 'bin/tool', './bin/tool', 'tool', 'dir/sub' }
for _, link in ipairs({ { 'dir-link', 'dir' }, { 'file-link', 'plain' }, { 'broken-link', 'absent' } }) do
  if vim.uv.fs_symlink(link[2], link[1], { dir = link[2] == 'dir' }) then names[#names + 1] = link[1] end
end
local function values(count, paths)
  local result = {}
  for i = 0, count - 1 do result[#result + 1] = ffi.string(paths[i]) end
  C.FreeWild(count, paths)
  return result
end
local rows = {}
for kind = 0, 3 do
  for _, extra in ipairs({ 0, 4, 8, 12, 64, 68, 72, 4096, 4096+8, 8192+64 }) do
    local flags = kind + extra
    local list = ffi.new('PathList[1]')
    list[0].itemsize = ffi.sizeof('char *')
    list[0].growsize = 2
    for _, name in ipairs(names) do
      C.addfile(list, name, flags)
      rows[#rows + 1] = { 'add', flags, name, tonumber(list[0].len) }
    end
    rows[#rows + 1] = { 'values', flags, values(list[0].len, list[0].data) }
  end
end
C.FreeWild(0, nil)
C.FreeWild(3, nil)
for _, expr in ipairs({
  [=[`=""`]=], [=[`="plain"`]=], [=[`=["plain", "dir", "absent"]`]=],
  [=[`=" \tplain\n\r\n dir\r\n\tabsent\n\t"`]=],
  [=[`="plain\nplain\n"`]=], [=[`="broken-link"`]=],
}) do
  for _, flags in ipairs({ 1, 2, 3, 7, 11, 64+3, 4096+3 }) do
    local text = ffi.new('char[?]', #expr + 1, expr)
    local pat = ffi.new('char *[1]', text)
    local count, output = ffi.new('int[1]'), ffi.new('char **[1]')
    local ok = C.gen_expand_wildcards(1, pat, count, output, flags)
    rows[#rows + 1] = { 'expand', expr, flags, ok, values(count[0], output[0]) }
  end
end
vim.env.PATH = oldpath
vim.api.nvim_set_current_dir(old)
vim.fn.delete(temp, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
