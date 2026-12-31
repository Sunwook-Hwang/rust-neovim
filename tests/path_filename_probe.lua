local ffi = require('ffi')
ffi.cdef[[
int path_fnamecmp(const char *, const char *);
int path_fnamencmp(const char *, const char *, size_t);
int shim_fnamecmp(const char *, const char *);
int shim_fnamencmp(const char *, const char *, size_t);
]]
local rows = {}
local src = { '', '/', '//', 'abc', 'ABC', 'A/B', 'a\\b', 'é', 'É', 'é', 'É',
              'Straße', 'STRASSE', 'ß', 'İ', 'ı', '\255x', '\226\130', '한글', '가나다' }
if jit.os == 'Windows' then src = {} end
local full, bounded
if vim.env.REOVIM_NAME_ORACLES then
  local mode = vim.v.progpath:find('/baseline/', 1, true) and 'baseline' or 'reovim'
  local shim = ffi.load(vim.env.REOVIM_NAME_ORACLES .. '/' .. mode .. '.so')
  full, bounded = shim.shim_fnamecmp, shim.shim_fnamencmp
  if mode == 'reovim' then
    assert(bounded('same', 'same', 32) == 0)
    assert(bounded('C:/file', '/file', 32) == 0)
  end
elseif jit.os == 'Windows' then
  full, bounded = ffi.C.path_fnamecmp, ffi.C.path_fnamencmp
end
for _, ignore in ipairs({ false, true }) do
  vim.o.fileignorecase = ignore
  for i, a in ipairs(src) do
    for j, b in ipairs(src) do
      local row = { 'native', ignore, i, j, ffi.C.path_fnamecmp(a, b) }
      for n = 0, math.max(#a, #b) + 1 do
        row[#row + 1] = ffi.C.path_fnamencmp(a, b, n)
      end
      rows[#rows + 1] = row
    end
  end
  if full then
    for _, pair in ipairs({
      { 'abc', 'abc' }, { 'abc', 'ABC' }, { 'a/b', 'A\\B' }, { 'a/', 'a\\' },
      { 'C:/abX', '/abZ' }, { '/abZ', 'C:/abX' }, { '/abZ', 'D:/abX' },
      { '/abc', 'file' }, { 'Name', '/name' }, { 'a/éX', 'a\\ÉZ' },
      { 'É', 'é' }, { '한글x', '한글z' }, { 'a/́X', 'a/́Z' },
    }) do
      local a, b = unpack(pair)
      local row = { 'windows', ignore, a, b, full(a, b) }
      -- Byte budgets ending on a grapheme boundary are portable C oracle cases.
      for _, n in ipairs({ 0, math.min(#a, #b) }) do
        row[#row + 1] = bounded(a, b, n)
      end
      rows[#rows + 1] = row
    end
  end
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
