-- Build spell files from dictionary and word-list fixtures and record messages and output bytes.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, hex(vim.inspect({ok, value}))}
end
local function raw(path)
  local f = io.open(path, 'rb'); if not f then return nil end
  local s = f:read('*a'); f:close(); return s
end
-- The suggestion file and the spell file both embed the build time; blank it.
local function build(label, args, files)
  record(label .. '_messages', function() return vim.fn.execute('mkspell! ' .. args) end)
  local stamp
  for _, f in ipairs(files) do
    local s = f:match('%.sug$') and raw(f)
    if s and #s >= 15 then stamp = s:sub(8, 15) end
  end
  for _, f in ipairs(files) do
    record(label .. '_' .. f, function()
      local s = raw(f); if not s then return 'missing' end
      local from = stamp and s:find(stamp, 1, true)
      if from then s = s:sub(1, from - 1) .. ('\0'):rep(8) .. s:sub(from + 8) end
      return {stamped = from ~= nil, hex(s)}
    end)
  end
end
local function fixture(name, aff, dic)
  vim.fn.writefile(aff, name .. '.aff', 'b')
  local lines = {tostring(#dic)}
  vim.list_extend(lines, dic); lines[#lines + 1] = ''
  vim.fn.writefile(lines, name .. '.dic', 'b')
end
local function one(name, aff, dic)
  fixture(name, aff, dic)
  build(name, name .. ' ' .. name, {name .. '.utf-8.spl', name .. '.utf-8.sug'})
end
vim.o.encoding = 'utf-8'; vim.o.verbose = 0

local aff = {'SET UTF-8', 'KEEPCASE k', 'RARE r', 'BAD b', 'NEEDAFFIX n', 'CIRCUMFIX x', 'NOSUGGEST g', 'ONLYINCOMPOUND o',
  'COMPOUNDROOT t', 'COMPOUNDFLAG c', 'COMPOUNDPERMITFLAG P', 'COMPOUNDFORBIDFLAG F',
  'PFX A Y 2', 'PFX A 0 re .', 'PFX A a o/x a', 'PFX U N 1', 'PFX U 0 un/Bn [^u]',
  'SFX B Y 3', 'SFX B 0 s/F [^sy]', 'SFX B y ies/P [^aeiou]y', 'SFX B 0 es/Dx s', 'SFX D N 2', 'SFX D 0 ing/kr [^e]', 'SFX D e ing/gc e',
  'SFX E Y 1', 'SFX E 0 ly/Bto .'}
local dic = {'ace/AB', 'bake/BD', 'city/BcE', 'sea/U', 'kiss/ABDEU', '# comment', '/ slash comment', '', '   ', 'bake/D', 'ace',
  'a\\/b/B', 'back\\\\slash/A', 'Kept/kB', 'rare/rD', 'forb/bA', 'need/nBU', 'circ/xAB', 'nosug/gE', 'only/oc', 'root/tcB',
  'trail/B   ', 'éclair/AB', 'ÉCOLE/U', 'MixedCase/BD', 'bake/BD', 'x/', 'y/Z'}
one('dc', aff, dic)
vim.o.verbose = 1; one('dv', aff, dic); vim.o.verbose = 0
local pp = vim.list_extend({'PFXPOSTPONE'}, aff); pp[1], pp[2] = pp[2], pp[1]
one('dp', pp, dic)
fixture('nc', {'SET UTF-8', 'SFX B Y 1', 'SFX B 0 s .'}, {})
vim.fn.writefile({'first/B', 'second', 'third/B', ''}, 'nc.dic', 'b')
build('nc', 'nc nc', {'nc.utf-8.spl'})
vim.fn.writefile({}, 'em.dic', 'b'); vim.fn.writefile({'SET UTF-8'}, 'em.aff', 'b')
build('em', 'em em', {'em.utf-8.spl'})
fixture('fnm', {'SET UTF-8', 'FLAG num', 'PFXPOSTPONE', 'COMPOUNDFLAG 9', 'NEEDAFFIX 8', 'CIRCUMFIX 7', 'PFX 1 Y 1', 'PFX 1 0 pre .',
  'PFX 2 N 1', 'PFX 2 0 anti/7 .', 'SFX 3 Y 2', 'SFX 3 0 ed/1,9 [^e]', 'SFX 3 0 d/2,7 e', 'SFX 4 Y 1', 'SFX 4 0 ness/3,8 .'},
  {'walk/1,3', 'bake/3,4,9', 'kind/4,2,1', 'stem/8,3', 'solo/9', 'duo/1,2,3,4,9'})
fixture('fl', {'SET UTF-8', 'FLAG long', 'PFXPOSTPONE', 'COMPOUNDRULE AaBb*Cc', 'PFX Pp Y 1', 'PFX Pp 0 pre .', 'PFX Qq Y 1',
  'PFX Qq a A a', 'SFX Ss Y 1', 'SFX Ss 0 s/PpAa .', 'SFX Tt N 1', 'SFX Tt 0 er/QqBbSs .'},
  {'alpha/PpSsAa', 'beta/QqTtBb', 'apple/QqPpCc', 'gamma/TtSs', 'delta'})
build('fl', 'fl fl', {'fl.utf-8.spl'})
build('fnm', 'fnm fnm', {'fnm.utf-8.spl'})
vim.fn.writefile({'SET ISO8859-1', 'SFX B Y 1', 'SFX B 0 s .'}, 'l1.aff', 'b')
vim.fn.writefile({'3', 'caf\233/B', 'na\239ve', 'plain/B', ''}, 'l1.dic', 'b')
build('l1', 'l1 l1', {'l1.utf-8.spl'})
record('l1_ascii', function() return {vim.fn.execute('mkspell! -ascii l1a l1'), hex(raw('l1a.ascii.spl') or 'missing')} end)
vim.fn.writefile({'SET euc-jp'}, 'cv.aff', 'b'); vim.fn.writefile({'2', 'ok', 'bad\255\255', 'fine', ''}, 'cv.dic', 'b')
build('cv', 'cv cv', {'cv.utf-8.spl'})
fixture('rg_AA', aff, {'colour/B', 'shared/AB', 'ace/D'}); fixture('rg_BB', aff, {'color/B', 'shared/AB', 'bake/E'})
build('regions', 'rg rg_AA rg_BB', {'rg.utf-8.spl'})

local function wordlist(name, lines, args)
  lines[#lines + 1] = ''
  vim.fn.writefile(lines, name .. '.txt', 'b')
  record(name .. '_messages', function() return vim.fn.execute('mkspell! ' .. (args or '') .. name .. '.txt') end)
  for _, f in ipairs(vim.fn.glob(name .. '.txt*.spl', false, true)) do
    record(name .. '_' .. f, function() return hex(raw(f)) end)
  end
  record(name .. '_files', function() return vim.fn.glob(name .. '*', false, true) end)
end
wordlist('wa', {'# comment', '', '   ', 'alpha', 'Beta', 'GAMMA', 'del/!', 'eps/=', 'zeta/?', 'eta/=?', 'theta/!?=', 'trail   ',
  'slash/', 'iota/x', 'kappa/?x!', 'lam/1', '/unknown line', 'é', 'MiXed/=', 'alpha'})
wordlist('wf', {'good', 'bad\2word', 'never'})
wordlist('wr', {'/regions=usgbnz', 'colour/2', 'color/1', 'both/12', 'all', 'none/4', 'zero/0', 'mix/1?', 'kiwi/3=', 'x/31',
  '/regions=au', '/encoding=latin1', 'late/2!'})
wordlist('wt', {'/regions=aabbccddeeffgghhii', 'word/1', '/encoding=utf-8', 'next'})
wordlist('we', {'/encoding=latin1', '/encoding=latin1', 'caf\233', 'na\239ve/=', 'plain', '/regions=xxyy', 'r\233gion/2'})
wordlist('wn', {'/encoding=no-such-encoding', 'word'})
wordlist('wv', {'/encoding=euc-jp', 'ok', 'bad\255\255', 'fine'})
wordlist('wx', {'plain', 'caf\195\169', 'na\195\175ve/!', 'ascii/?'}, '-ascii ')
vim.o.verbose = 1; wordlist('wb', {'one', 'two/=', 'three/?'}); vim.o.verbose = 0
-- A sound-folding dictionary large enough for multi-byte word-number offsets, then use it.
local syl = {'ba', 'ce', 'di', 'fo', 'gu', 'ha', 'je', 'ki', 'lo', 'mu', 'na', 'pe', 'ro', 'su', 'ta', 've'}
local sw, x = {}, 5
for i = 1, 1500 do
  local w = ''
  for _ = 1, 2 + i % 3 do x = (x * 1103515245 + 12345) % 2147483648; w = w .. syl[1 + x % #syl] end
  sw[#sw + 1] = w .. (i % 5 == 0 and '/S' or '')
end
fixture('sg', {'SET UTF-8', 'SFX S Y 1', 'SFX S 0 s .', 'SAL B P', 'SAL D T', 'SAL G K', 'SAL V F', 'SAL A _', 'SAL E _',
  'SAL I _', 'SAL O _', 'SAL U _', 'SAL C K', 'SAL J K'}, sw)
build('sg', 'sg sg', {'sg.utf-8.spl', 'sg.utf-8.sug'})
record('sg_use', function()
  vim.fn.mkdir('spell', 'p')
  vim.fn.rename('sg.utf-8.spl', 'spell/sg.utf-8.spl'); vim.fn.rename('sg.utf-8.sug', 'spell/sg.utf-8.sug')
  vim.o.runtimepath = vim.fn.getcwd(); vim.o.spelllang = 'sg'; vim.o.spell = true
  local out = {}
  for _, sps in ipairs({'best', 'double', 'fast'}) do
    vim.o.spellsuggest = sps
    for _, w in ipairs({'bacedi', 'pasedy', 'foguha', 'kilomu', 'zzzz', 'tavero', 'mugus'}) do
      out[#out + 1] = {sps, w, vim.fn.spellbadword(w), vim.fn.spellsuggest(w, 8), vim.fn.soundfold(w)}
    end
  end
  return out
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
