local ffi = require('ffi')
ffi.cdef[[
int pathcmp(const char *, const char *, int);
bool path_with_extension(const char *, const char *);
bool same_directory(const char *, const char *);
bool match_suffix(const char *);
]]
local C, rows = ffi.C, {}
local names = {
  '', '/', '//', 'a/', 'a', 'a//', 'a/b', 'a:b', 'a\\b', 'A/B', 'ä', 'Ä',
  'ß', 'SS', 'é', 'e', 'a/́', 'a/́/b', 'a/👩‍💻', 'x/\255', 'x/\254',
}
local temporary = vim.fn.tempname()
vim.fn.mkdir(temporary .. '/a', 'p')
local before = vim.fn.getcwd()
vim.api.nvim_set_current_dir(temporary)
local cwd = vim.fn.getcwd()
for _, name in ipairs({ 'z', 'Q', 'b', 'ß', 'Á', 'a/leaf', 'a/Leaf2' }) do
  vim.fn.writefile({}, name)
end
for _, ignore in ipairs({ false, true }) do
  vim.o.fileignorecase = ignore
  for _, cm in ipairs({ 'internal,keepascii', 'internal', '' }) do
    vim.o.casemap = cm
    for i, a in ipairs(names) do
      for j, b in ipairs(names) do
        local row = { 'compare', ignore, cm, i, j }
        for _, cap in ipairs({ -1, 0, 1, 2, 3, 6, 12 }) do
          row[#row + 1] = C.pathcmp(a, b, cap)
        end
        rows[#rows + 1] = row
      end
    end
  end
  for _, name in ipairs({ '', 'file', 'a.TXT', '.vim', 'a.b/c', 'double.', 'f.Ä', 'x.\255' }) do
    for _, ext in ipairs({ '', 'txt', 'TXT', 'vim', 'ä', 'b/c', '\255' }) do
      rows[#rows + 1] = { 'ext', ignore, C.path_with_extension(name, ext) }
    end
  end
  for _, suffixes in ipairs({ '', '.bak', '.BAK,.x', ',.x', '.', '.vim,.vimrc', '.a\\,b,.b',
                               ('.'):rep(3), ('x'):rep(29), ('x'):rep(33) }) do
    vim.o.suffixes = suffixes
    for _, name in ipairs({ '', 'a', '.bak', 'dir.x/name', 'name.BAK', 'name.vimrc', 'a.a,b',
                            'a.x', 'a.b', ('x'):rep(30), ('x'):rep(33), '한글' }) do
      rows[#rows + 1] = { 'suffix', ignore, suffixes, name, C.match_suffix(name) }
    end
  end
  for _, a in ipairs({ 'a/first', 'A/new', cwd .. '/a//x', cwd .. '/b/x', './first' }) do
    for _, b in ipairs({ cwd .. '/a/new', cwd .. '/a///second', cwd .. '/A/q', cwd .. '/second' }) do
      rows[#rows + 1] = { 'directory', ignore, C.same_directory(a, b) }
    end
  end
  rows[#rows + 1] = { 'null-directory', ignore, C.same_directory(nil, cwd), C.same_directory(cwd, nil) }
  rows[#rows + 1] = { 'glob-order', ignore, vim.fn.glob('**/*', true, true) }
end
vim.api.nvim_set_current_dir(before)
vim.fn.delete(temporary, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
