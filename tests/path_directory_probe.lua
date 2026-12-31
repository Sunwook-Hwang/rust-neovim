local ffi = require('ffi')
ffi.cdef[[
char *concat_fnames(const char *, const char *, bool);
char *concat_fnames_realloc(char *, const char *, bool);
char *xstrdup(const char *);
void xfree(void *);
bool add_pathsep(char *);
bool dir_of_file_exists(char *);
const char *gettail_dir(const char *);
]]
local C = ffi.C
local rows = {}
local function hex(s)
  return (s:gsub('.', function(c) return string.format('%02x', c:byte()) end))
end
local paths = {
  '', 'leaf', '/', '//', 'alpha//beta/', 'alpha///beta//gamma',
  '.', '..', 'C:', 'C:\\dir\\', 'C:/dir', 'á/한글', 'a/́', 'a/́/b',
  'a👩‍💻/b', 'a/\255bad', '\226\130/x', 'uri://host/path', '././',
}
for _, first in ipairs(paths) do
  local input = ffi.new('char[?]', #first + 1, first)
  local offset = C.gettail_dir(input) - ffi.cast('const char *', input)
  rows[#rows + 1] = { 'tail', hex(first), tonumber(offset) }
  for _, second in ipairs({ '', '/', 'leaf', '/leaf', '한글', '\255x' }) do
    for _, sep in ipairs({ false, true }) do
      local copy = C.concat_fnames(first, second, sep)
      local grown = C.concat_fnames_realloc(C.xstrdup(first), second, sep)
      local joined = ffi.string(copy)
      assert(ffi.string(grown) == joined)
      C.xfree(grown)
      C.xfree(copy)
      rows[#rows + 1] = { 'join', hex(first), hex(second), sep, hex(joined) }
    end
  end
end

-- The native limit is at least 4096, and can use a larger OS PATH_MAX.
for _, len in ipairs({ 0, 1, 4093, 4094, 4095, 4096, 4097, 32768 }) do
  for _, tail in ipairs({ '', '/', '\\', ':' }) do
    local source = ('x'):rep(len) .. tail
    local input = ffi.new('char[?]', #source + 3, source)
    input[#source + 2] = 37
    local ok = C.add_pathsep(input)
    local result = ffi.string(input)
    assert(result:sub(1, #source) == source and input[#source + 2] == 37)
    rows[#rows + 1] = { 'separator', len, tail, ok, result:sub(#source + 1) }
  end
end

local cwd = vim.fn.getcwd()
local tmp = vim.fn.tempname()
vim.fn.mkdir(tmp .. '/dir/sub', 'p')
vim.fn.writefile({ 'x' }, tmp .. '/file')
vim.api.nvim_set_current_dir(tmp)
for _, path in ipairs({ '', 'bare', '.', './bare', 'file', 'file/child', 'missing/child',
                        '/child', 'dir/sub/new', 'dir/sub/', 'dir///tail', 'dir/../file' }) do
  local input = ffi.new('char[?]', #path + 1, path)
  local exists = C.dir_of_file_exists(input)
  assert(ffi.string(input) == path)
  rows[#rows + 1] = { 'directory', path, exists }
end
vim.api.nvim_set_current_dir(cwd)
vim.fn.delete(tmp, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
