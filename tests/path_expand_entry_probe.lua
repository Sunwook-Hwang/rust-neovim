local ffi = require('ffi')
ffi.cdef[[
int expand_wildcards(int, char **, int *, char ***, int);
int expand_wildcards_eval(char **, int *, char ***, int);
void path_guess_exepath(const char *, char *, size_t);
void FreeWild(int, char **);
extern char NameBuff[];
]]
local C, rows = ffi.C, {}
local tmp, old = vim.fn.tempname(), vim.fn.getcwd()
local oldpath = vim.env.PATH
for _, name in ipairs({ 'dir', 'a', 'b', 'bin' }) do vim.fn.mkdir(tmp .. '/' .. name, 'p') end
vim.api.nvim_set_current_dir(tmp)
local cwd = vim.uv.cwd()
local function normalize(s) return (s:gsub(vim.pesc(cwd), '<cwd>')) end
for _, file in ipairs({ 'x', 'x.bak', 'xy', 'x.o', 'a/x', 'b/x', 'b/unique', 'dir/other', 'bin/tool' }) do
  vim.fn.writefile({}, file)
end
assert(vim.uv.fs_chmod('bin/tool', 493))
local function run(patterns, flags, eval)
  local strings, pats = {}, ffi.new('char *[?]', #patterns)
  for i, pat in ipairs(patterns) do
    strings[i] = ffi.new('char[?]', #pat + 1, pat)
    pats[i-1] = strings[i]
  end
  local n, files = ffi.new('int[1]'), ffi.new('char **[1]')
  local ok = eval and C.expand_wildcards_eval(pats, n, files, flags)
                   or C.expand_wildcards(#patterns, pats, n, files, flags)
  local matches = {}
  for i = 0, n[0] - 1 do matches[i+1] = normalize(ffi.string(files[0][i])) end
  rows[#rows + 1] = { 'expand', patterns, flags, eval, ok, files[0] ~= nil, matches }
  C.FreeWild(n[0], files[0])
end
vim.o.path = 'a,b,'
vim.o.cdpath = 'a,b'
for _, ignore in ipairs({ '', '*.bak', 'x*,*/other', '*' }) do
  vim.o.wildignore = ignore
  for _, suffixes in ipairs({ '.bak,.o', '', ',' }) do
    vim.o.suffixes = suffixes
    for _, flags in ipairs({ 3, 3+4, 3+16, 3+32, 3+128, 3+128+8, 3+131072 }) do
      run({ 'x*', 'b/*' }, flags, false)
      run({ 'none' }, flags, false)
    end
  end
end
vim.o.wildignore = ''
vim.cmd.edit('x')
vim.cmd.edit('missing-buffer')
for _, pattern in ipairs({ '%', '%*', '%:t*', '#', '#*', '<cfile>', '<unknown>', 'x*' }) do
  for _, flags in ipairs({ 3, 3+4, 3+16, 3+32 }) do run({ pattern }, flags, true) end
end
vim.cmd('bwipeout!')
for pi, path in ipairs({ '', 'bin', 'missing:bin', ':bin', 'missing::bin', (cwd .. '/bin') }) do
  vim.env.PATH = path
  for _, name in ipairs({ 'tool', 'none', './bin/tool', 'bin/tool', '/abs/tool', '~/file' }) do
    for _, cap in ipairs({ 1, 5, 4096 }) do
      if cap == 4096 or path == '' or not name:find('/', 1, true) or name:match('^[~/]') then
        local buf = ffi.new('char[?]', cap+1)
        buf[cap] = 37
        ffi.copy(C.NameBuff, 'initial\0', 8)
        C.path_guess_exepath(name, buf, cap)
        assert(buf[cap] == 37)
        rows[#rows + 1] = { 'guess', pi, name, cap, normalize(ffi.string(buf)), normalize(ffi.string(C.NameBuff)) }
      end
    end
  end
end
vim.env.PATH = oldpath
vim.api.nvim_set_current_dir(old)
vim.fn.delete(tmp, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
