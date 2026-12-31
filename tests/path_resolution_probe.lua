local ffi = require('ffi')
ffi.cdef[[
int vim_FullName(const char *, char *, size_t, bool);
int path_full_dir_name(char *, char *, size_t);
char *FullName_save(const char *, bool);
char *save_abs_path(const char *);
char *fix_fname(const char *);
void xfree(void *);
]]
local C = ffi.C
local rows = {}
local before = vim.fn.getcwd()
local tmp = vim.fn.tempname()
vim.fn.mkdir(tmp .. '/work/dir/sub', 'p')
vim.fn.writefile({ 'contents' }, tmp .. '/work/file')
local root = assert(vim.uv.fs_realpath(tmp))
local has_link = vim.uv.fs_symlink(root .. '/work/dir/sub', root .. '/work/link', { dir = true })
vim.api.nvim_set_current_dir(root .. '/work')

local function normalize(path)
  if path:sub(1, #root) == root then
    return '<root>' .. path:sub(#root + 1)
  elseif #path > 0 and root:sub(1, #path) == path then
    return '<root-prefix:' .. #path .. '>'
  elseif #path > 256 then
    return '<long:' .. #path .. '>' .. vim.fn.sha256(path)
  end
  return path
end
local function owned(label, input, result)
  local value = result ~= nil and normalize(ffi.string(result)) or false
  C.xfree(result)
  rows[#rows + 1] = { label, normalize(input or ''), value }
end

local names = { '', '.', '..', 'bare', './bare', '../bare', 'dir', 'dir/', 'dir//leaf',
  'dir/sub/..', 'dir/sub/../leaf', 'file/leaf', 'missing/leaf', 'missing/../leaf',
  '~', '~/missing', 'C:relative', 'a\\b', 'uri://host/../leaf', 'foo+bar:/path',
  'dir/한글', root .. '/work/dir/sub/../leaf', root .. '/missing/leaf', ('a'):rep(4100) }
if has_link then
  vim.list_extend(names, { 'link/', 'link/..', 'link/missing', root .. '/work/link/leaf' })
end
for _, name in ipairs(names) do
  for _, force in ipairs({ false, true }) do
    owned('save-' .. tostring(force), name, C.FullName_save(name, force))
    for _, cap in ipairs({ 1, 4, 16, 256, 4096 }) do
      -- Short limits exercise truncation, realpath and append failures. For
      -- bare relative paths the C cwd service needs room for its diagnostic.
      if cap <= #name or cap >= 256 or (name:find('/') and name:sub(-2) ~= '..') then
        local out = ffi.new('char[?]', cap + 1)
        out[cap] = 37
        local ok = C.vim_FullName(name, out, cap, force)
        assert(out[cap] == 37)
        rows[#rows + 1] = { 'full', normalize(name), force, cap, ok, normalize(ffi.string(out)) }
      end
    end
  end
  owned('absolute', name, C.save_abs_path(name))
  owned('fix', name, C.fix_fname(name))
end
for _, name in ipairs({ '', '.', '..', 'dir', 'file', 'missing', 'missing/sub', '~/missing',
                        root .. '/work/dir', root .. '/missing' }) do
  for _, cap in ipairs({ 8, 256, 4096 }) do
    if name ~= '' or cap >= 256 then
      local out = ffi.new('char[?]', cap + 1, 'keep')
      local directory = ffi.new('char[?]', #name + 1, name)
      out[cap] = 37
      local ok = C.path_full_dir_name(directory, out, cap)
      assert(out[cap] == 37 and ffi.string(directory) == name)
      rows[#rows + 1] = { 'directory', normalize(name), cap, ok, normalize(ffi.string(out)) }
    end
  end
end
local out = ffi.new('char[32]', 'previous')
rows[#rows + 1] = { 'null-name', C.vim_FullName(nil, out, 32, false), ffi.string(out) }
owned('null-save', nil, C.FullName_save(nil, false))
vim.api.nvim_set_current_dir(before)
vim.fn.delete(tmp, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
