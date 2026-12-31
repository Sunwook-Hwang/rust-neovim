-- Build spell files through the word-tree owner and record their bytes and messages.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, hex(vim.inspect({ok, value}))}
end
local function bytes(path)
  local f = io.open(path, 'rb'); if not f then return 'missing' end
  local s = f:read('*a'); f:close(); return hex(s)
end
local syll = {'ba','ce','di','fo','gu','ha','je','ki','lo','mu','na','pe','qi','ro','su','ta','ve','wi','xo','yu','za','é','ß','한','字'}
local function words(n, seed)
  local out, x = {}, seed
  for i = 1, n do
    local w = ''
    for _ = 1, 2 + (i % 4) do x = (x * 1103515245 + 12345) % 2147483648; w = w .. syll[1 + x % #syll] end
    if i % 7 == 0 then w = w:sub(1, 1):upper() .. w:sub(2) end
    if i % 31 == 0 then w = w:upper() end
    if i % 41 == 0 then w = w:sub(1, 2) .. w:sub(3):upper() end
    out[#out + 1] = w
  end
  return out
end
local function dic(name, list, flag)
  local lines = {tostring(#list)}
  for i, w in ipairs(list) do lines[#lines + 1] = w .. (flag and flag(i) or '') end
  vim.fn.writefile(lines, name .. '.dic')
end
local function build(label, args, files)
  record(label .. '_messages', function() return vim.fn.execute('mkspell! ' .. args) end)
  for _, f in ipairs(files) do record(label .. '_' .. f, function() return bytes(f) end) end
end
vim.o.encoding = 'utf-8'; vim.o.verbose = 0
for _, mem in ipairs({'460000,2000,500', '100,16,10', '16,16,50'}) do
  vim.o.mkspellmem = mem
  local tag = mem:gsub(',', '_')
  vim.fn.writefile({'SET UTF-8'}, 'pl.aff')
  dic('pl', words(mem == '16,16,50' and 300 or 3000, 7))
  build('plain_' .. tag, 'pl pl', {'pl.utf-8.spl'})
  -- Original C crashes when affix fixtures compress mid-build; keep them at the default memory setting.
  if mem ~= '460000,2000,500' then goto continue end
  vim.fn.writefile({'SET UTF-8', 'PFXPOSTPONE', 'COMPOUNDFLAG c', 'PFX A Y 2', 'PFX A 0 re .', 'PFX A 0 un [^u]',
    'SFX B Y 2', 'SFX B 0 s [^s]', 'SFX B 0 es s', 'KEEPCASE k', 'RARE r', 'BAD b', 'NEEDAFFIX n'}, 'af.aff')
  dic('af', words(mem == '16,16,50' and 200 or 1500, 11), function(i)
    return ({'/A', '/B', '/AB', '/c', '/k', '/r', '/b', '/ABn', '', '/Ac'})[1 + i % 10] end)
  build('affix_' .. tag, 'af af', {'af.utf-8.spl'})
  ::continue::
end
vim.o.mkspellmem = '460000,2000,500'
for _, r in ipairs({'AA', 'BB', 'CC'}) do
  vim.fn.writefile({'SET UTF-8'}, 'rg_' .. r .. '.aff')
  dic('rg_' .. r, words(400, r:byte()))
end
build('regions', 'rg rg_AA rg_BB rg_CC', {'rg.utf-8.spl'})
vim.fn.writefile({'SET UTF-8', 'SOFOFROM abcdefghijklmnopqrstuvwxyz', 'SOFOTO   ebctefghejklnnepkrstevvkesz'}, 'sf.aff')
dic('sf', words(600, 23))
record('sugtree_messages', function() return vim.fn.execute('mkspell! sf sf') end)
record('sugtree_sizes', function() return {vim.fn.getfsize('sf.utf-8.spl'), vim.fn.getfsize('sf.utf-8.sug')} end)
record('sugtree_use', function()
  vim.o.runtimepath = vim.fn.getcwd(); vim.fn.mkdir('spell', 'p')
  vim.fn.rename('sf.utf-8.spl', 'spell/sf.utf-8.spl'); vim.fn.rename('sf.utf-8.sug', 'spell/sf.utf-8.sug')
  vim.o.spelllang = 'sf'; vim.o.spell = true
  local out = {}
  for _, w in ipairs({'bacedi', 'fogu', 'hajeki', 'zzzz', 'Bace'}) do
    out[#out + 1] = {vim.fn.spellbadword(w), vim.fn.spellsuggest(w, 5), vim.fn.soundfold(w)}
  end
  return out
end)
vim.fn.writefile({'SET UTF-8'}, 'bd.aff')
vim.fn.writefile({'6', 'good', 'ba\1d', 'sl/', 'tab\tbed', 'fine/', 'a/b/c'}, 'bd.dic')
vim.o.verbose = 1
build('invalid', 'bd bd', {'bd.utf-8.spl'})
vim.fn.writefile({'alpha', 'Beta', 'GAMMA', 'del/!', 'eps/=', 'zeta/?', '/regions=usgb', 'eta/1', 'theta/2', 'bad\2word'}, 'wl.txt')
build('wordlist', 'wl wl.txt', {'wl.utf-8.spl'})
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
