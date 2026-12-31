local ffi = require('ffi')
ffi.cdef[[
size_t simplify_filename(char *);
int path_full_compare(const char *, const char *, bool, bool);
void path_fix_case(char *);
size_t reovim_path_simplify(char *, unsigned, const void *);
]]
local C, rows = ffi.C, {}
local temp, old = vim.fn.tempname(), vim.fn.getcwd()
vim.fn.mkdir(temp .. '/dir/inner', 'p')
vim.fn.mkdir(temp .. '/Other', 'p')
vim.api.nvim_set_current_dir(temp)
vim.fn.writefile({}, 'FileName')
vim.fn.writefile({}, 'Other/item')
local names = { '', '.', '..', './', 'dir', 'dir/inner', 'Other', 'FileName', 'missing', 'ḋ/한글' }
local links = {
  { 'child-link', 'dir', true }, { 'deep-link', 'dir/inner', true },
  { 'broken', 'no-target', false }, { 'file-link', 'FileName', false },
}
for _, v in ipairs(links) do
  if vim.uv.fs_symlink(v[2], v[1], { dir = v[3] }) then names[#names + 1] = v[1] end
end
if vim.uv.fs_link('FileName', 'hard-link') then names[#names + 1] = 'hard-link' end
local function simplify(s)
  local buf = ffi.new('char[?]', #s + 2, s)
  buf[#s + 1] = 37
  local n = C.simplify_filename(buf)
  assert(buf[#s + 1] == 37)
  rows[#rows + 1] = { 'simplify', s, tonumber(n), { ffi.string(buf, #s + 1):byte(1, -1) } }
end
for _, prefix in ipairs({ '', './', '../', '///rvi-nonexistent/', '//rvi-nonexistent/', 'dir/../' }) do
  for _, name in ipairs(names) do
    for _, suffix in ipairs({ '', '/', '/.', '/./x', '/..', '/..///', '/../file',
                              '/x/../..', '/.//./../', '/..//../dir/../z' }) do
      simplify(prefix .. name .. suffix)
    end
  end
end
for _, s in ipairs({ '/', '//', '///', '////', './//', './..', 'a/́b/../file', 'a/́/../b', 'a/./́/b', 'c:/d/../e' }) do
  simplify(s)
end
-- The Rust traversal also bounds repeated parents after a separator and
-- combining mark were removed together at the start of a relative path.
if pcall(function() return C.reovim_path_simplify end) then
  local name = 'first/́second/../../last'
  local buf = ffi.new('char[?]', #name + 1, name)
  assert(C.simplify_filename(buf) == 4 and ffi.string(buf) == 'last')
end
local oldenv = vim.env.REOVIM_PATH_ALIAS
vim.env.REOVIM_PATH_ALIAS = 'FileName'
local compare_names = { 'FileName', 'Other/item', 'missing', './missing', 'FILEname', '$REOVIM_PATH_ALIAS',
                        'dir/../missing', 'dir/inner', 'child-link', 'deep-link', 'broken', 'hard-link', 'file-link' }
for _, fold in ipairs({ false, true }) do
  vim.o.fileignorecase = fold
  for i, a in ipairs(compare_names) do
    for j, b in ipairs(compare_names) do
      local row = { 'id', fold, i, j }
      for _, check in ipairs({ false, true }) do
        for _, expand in ipairs({ false, true }) do
          row[#row + 1] = C.path_full_compare(a, b, check, expand)
        end
      end
      rows[#rows + 1] = row
    end
  end
end
vim.env.REOVIM_PATH_ALIAS = oldenv
for _, s in ipairs({ '.', '/', 'FileName', 'filename', 'FILENAME', './filename', 'Other/ITEM',
                     'other/item', 'missing', 'dir/inner/', 'file-link', 'broken', 'hard-link' }) do
  local buf = ffi.new('char[?]', #s + 1, s)
  C.path_fix_case(buf)
  rows[#rows + 1] = { 'case', s, ffi.string(buf) }
end
vim.api.nvim_set_current_dir(old)
vim.fn.delete(temp, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
