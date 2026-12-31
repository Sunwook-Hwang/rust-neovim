local ffi = require('ffi')
ffi.cdef[[
int gen_expand_wildcards(int, char **, int *, char ***, int);
void FreeWild(int, char **);
]]
local C, rows = ffi.C, {}
local tmp, old = vim.fn.tempname(), vim.fn.getcwd()
for _, dir in ipairs({ 'a/b/c', 'a/bb', 'ab/b', '.hidden/sub', 'dir[', 'dir*', 'É/Ω' }) do
  assert(vim.fn.mkdir(tmp .. '/' .. dir, 'p') == 1)
end
vim.api.nvim_set_current_dir(tmp)
for _, file in ipairs({ 'a.txt', 'A.C', 'a/leaf', 'a/b/leaf', 'a/b/c/leaf', 'a/bb/leaf',
                        '.hidden/sub/leaf', 'ab/b/Leaf', 'É/Ω/leaf', 'dir[/a.c', 'dir*/b.c',
                        'a/[lit]', 'a/leaf*', 'a/.dot', 'a/.dot.txt' }) do
  vim.fn.writefile({}, file)
end
assert(vim.uv.fs_symlink('no-such-file', 'dangling'))
assert(vim.uv.fs_symlink('a/b/leaf', 'link-to-file'))
local function run(pat, flags)
  local name = ffi.new('char[?]', #pat + 1, pat)
  local n, files = ffi.new('int[1]'), ffi.new('char **[1]')
  local result = C.gen_expand_wildcards(1, ffi.new('char *[1]', name), n, files, flags)
  local matches = {}
  for i = 0, n[0] - 1 do matches[#matches + 1] = ffi.string(files[0][i]) end
  rows[#rows + 1] = { pat, flags, vim.o.fileignorecase, result, files[0] ~= nil, matches }
  C.FreeWild(n[0], files[0])
end
for _, ic in ipairs({ false, true }) do
  vim.o.fileignorecase = ic
  for _, pat in ipairs({ '*', '.*', 'a/.*', '?', '[a-z]*', 'a*/b*/*', '**/leaf', '**/l*', 'a/**',
                         '**/*.C', 'a**/leaf', 'a/**/**/leaf', 'missing/**', 'a/l*',
                         [[dir\[/*.c]], [[dir\*/*.c]], [=[a/\[lit\]]=], [[a*/leaf\*]],
                         'é/ω/leaf', 'dang*', '[[]', '**/.*' }) do
    for _, flags in ipairs({ 1, 2, 3, 3+4, 3+8, 3+256, 3+512, 3+1024, 3+4096, 3+16384, 3+262144 }) do
      run(pat, flags)
    end
  end
end
vim.api.nvim_set_current_dir(old)
vim.fn.delete(tmp, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
