local ffi = require('ffi')
ffi.cdef[[
int path_head_length(void);
void shorten_dir(char *);
char *path_try_shorten_fname(char *);
]]
local C, rows = ffi.C, {}
local old = vim.fn.getcwd()
local tmp = vim.fn.tempname()
local files = { 'same.txt', 'a/same.txt', 'b/same.txt', 'b/a/same.txt', 'b/a/unique.txt',
                'a/Leaves.txt', 'b/leaves.txt', 'a/.hidden.txt', 'b/a/한글.txt', 'space here/name.txt',
                'comma,dir/comma.txt', 'current/deep/current.txt', 'current/editor' }
for _, file in ipairs(files) do
  vim.fn.mkdir(vim.fn.fnamemodify(tmp .. '/' .. file, ':h'), 'p')
  vim.fn.writefile({}, tmp .. '/' .. file)
end
vim.api.nvim_set_current_dir(tmp)
local cwd = vim.uv.cwd()
local function normalize(path)
  return (path:gsub(vim.pesc(cwd), '<cwd>'))
end
rows[#rows + 1] = { 'head', C.path_head_length(), C.path_try_shorten_fname(nil) == nil }
for _, name in ipairs({ '', '/', 'a', 'a///b', 'a/́/b', 'a/👩‍💻/한글', 'a/.dotdir/foo',
                        '~x/..abc/.', 'x/\255xx/y', 'x/y/', cwd, cwd .. '/',
                        cwd .. '/a/한글', cwd .. '//b/unique.txt', cwd .. '-other/file' }) do
  local str = ffi.new('char[?]', #name + 1, name)
  local shortened = C.path_try_shorten_fname(str)
  local suffix = normalize(ffi.string(shortened))
  assert(ffi.string(str) == name)
  C.shorten_dir(str)
  -- Record directory shortening on fixed input. Its output for absolute
  -- temp paths contains a different generated directory in each editor.
  local abbreviated = false
  if name:sub(1, #cwd) ~= cwd then abbreviated = { ffi.string(str):byte(1, -1) } end
  rows[#rows + 1] = { 'short', { suffix:byte(1, -1) }, abbreviated }
end
for _, named in ipairs({ false, true }) do
  if named then vim.cmd.edit('current/editor') end
  for pi, path in ipairs({ 'a,b', 'b,a', 'a,b,b/a', 'a,b,', ',a,b', 'a,b,a', './deep,a',
                           'a/**,b/**', 'space\\ here,comma\\,dir,a', cwd .. '/b/a,a',
                           'invalid`dir,uri://skip,a', '.,./deep,,' }) do
    vim.o.path = path
    for _, ignore in ipairs({ false, true }) do
      vim.o.fileignorecase = ignore
      for _, pat in ipairs({ '*', '*.txt', '**/*.txt', 'same*', '*eaves*', 'zz-no-match' }) do
        local matches = vim.fn.getcompletion(pat, 'file_in_path')
        for i, value in ipairs(matches) do matches[i] = normalize(value) end
        rows[#rows + 1] = { 'search', named, pi, ignore, pat, matches }
      end
    end
  end
end
vim.cmd('bwipeout!')
vim.api.nvim_set_current_dir(old)
vim.fn.delete(tmp, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
