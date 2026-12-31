-- Build spell files from affix fixtures and record messages and output bytes.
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

one('fl', {'SET UTF-8', 'FLAG long', 'KEEPCASE Kc', 'RARE Ra', 'BAD Bd', 'NEEDAFFIX Na', 'CIRCUMFIX Ci',
  'NOSUGGEST Ns', 'PFX Aa Y 2', 'PFX Aa 0 re .', 'PFX Aa 0 un/Bb [^u]', 'SFX Bb Y 3', 'SFX Bb 0 s [^sy]',
  'SFX Bb y ies y', 'SFX Bb 0 es/Ra s', 'SFX Cc N 1', 'SFX Cc 0 ing .'},
  {'work/AaBb', 'play/Bb', 'city/BbCc', 'Paris/Kc', 'odd/Ra', 'wrng/Bd', 'stem/NaBb', 'rude/Ns', 'kiss/AaBbCc', 'plain', 'é/Aa'})
one('fn', {'SET UTF-8', 'FLAG num', 'KEEPCASE 900', 'RARE 0', 'COMPOUNDFLAG 77', 'PFX 1 Y 1', 'PFX 1 0 pre .',
  'SFX 20 Y 2', 'SFX 20 0 ed [^e]', 'SFX 20 0 d/1,77 e', 'SFX 65000 N 1', 'SFX 65000 0 ly .'},
  {'walk/1,20', 'bake/20,65000', 'Rome/900', 'rarely/0', 'join/77,1', 'solo', 'mix/20,1,77,65000'})
one('fc', {'SET UTF-8', 'FLAG caplong', 'KEEPCASE Kk', 'RARE r', 'PFX Aa Y 1', 'PFX Aa 0 in .', 'SFX b Y 1',
  'SFX b 0 er .', 'SFX Zz Y 1', 'SFX Zz 0 est/b .'}, {'tall/AabZz', 'low/bAa', 'Oslo/Kk', 'seldom/r', 'grand/Zz'})
one('fu', {'SET UTF-8', 'NAME Probe dictionary  with spaces', 'VERSION 1.2 # kept', 'HOME example', 'AUTHOR Somebody Else',
  'EMAIL a@b', 'COPYRIGHT none', 'TRY abc', 'MIDWORD \'-', 'KEP k', 'RAR r', 'FORBIDDENWORD f', 'NEEDAFFIX n',
  'CIRCUMFIX x', 'NOSUGGEST g', 'ONLYINCOMPOUND o', 'COMPOUNDROOT t', 'COMPOUNDFORBIDFLAG F', 'COMPOUNDPERMITFLAG P',
  'COMPOUNDRULES 2', 'COMPOUNDRULE c+', 'COMPOUNDRULE se*c', 'COMPOUNDRULE 3', 'COMPOUNDWORDMAX 4', 'COMPOUNDMIN 2',
  'COMPOUNDSYLMAX 9', 'SYLLABLE aeiouy/ee/ou', 'CHECKCOMPOUNDDUP', 'CHECKCOMPOUNDREP # note', 'CHECKCOMPOUNDCASE',
  'CHECKCOMPOUNDTRIPLE', 'CHECKCOMPOUNDPATTERN 2', 'CHECKCOMPOUNDPATTERN oo e', 'CHECKCOMPOUNDPATTERN ss s',
  'CHECKCOMPOUNDPATTERN oo e', 'NOBREAK', 'NOSPLITSUGS', 'NOCOMPOUNDSUGS', 'IGNOREEXTRA',
  'PFX A Y 2 S', 'PFX A 0 re . extra', 'PFX A 0 un/FP [^u]', 'PFX A Y 1', 'PFX A a o/P a',
  'SFX B Y 3', 'SFX B 0 s/F [^s]', 'SFX B y ies/P [^aeiou]y', 'SFX B 0 es/c s -', 'SFX D N 2 # c', 'SFX D 0 0 .', 'SFX D e ing/FPB e',
  'FOL abc', 'LOW abc', 'UPP ABC', 'REP 3', 'REP f ph', 'REP ph_x f_y', 'REP é e # c', 'REPSAL 1', 'REPSAL a_b c',
  'MAP 2', 'MAP aáà', 'MAP eéè', 'MAP uü', 'SAL followup true', 'SAL collapse_result 1', 'SAL remove_accents false',
  'SAL AH(AEIOUY)-^ *H', 'SAL B _', 'SAL C(EIY)- S', 'SAL Z S', 'COMMON the of and', 'COMMON the é'},
  {'ace/AB', 'bake/BD', 'city/Bc', 'sea/s', 'end/e', 'cat/c', 'Kept/k', 'rare/r', 'forb/f', 'need/nB', 'circ/xAB',
   'nosug/g', 'only/oc', 'root/tc', 'aunt/AFP', 'miss/BD', 'ésprit/A', 'plain'})
one('pp', {'SET UTF-8', 'PFXPOSTPONE', 'COMPOUNDFLAG c', 'COMPOUNDPERMITFLAG P', 'COMPOUNDFORBIDFLAG F',
  'PFX A Y 3', 'PFX A 0 re .', 'PFX A 0 un [^u]', 'PFX A 0 un [^u]', 'PFX U Y 2', 'PFX U a A a', 'PFX U é É .',
  'PFX V N 2', 'PFX V b Bb b', 'PFX V 0 x/c .', 'PFX W Y 1', 'PFX W 0 0 .', 'PFX X Y 2', 'PFX X 0 pre/P .', 'PFX X ab c ab',
  'PFX Y Y 1', 'PFX Y 0 für/F ü', 'SFX S Y 1', 'SFX S 0 s .'},
  {'apple/AU', 'élan/UAS', 'ball/VS', 'word/WX', 'about/XS', 'über/Yc', 'plain/c', 'able/AUVWXYS'})
one('er', {'SET UTF-8', 'FLAG wide', 'RARE r', 'FLAG long', 'COMPOUNDRULES x', 'COMPOUNDWORDMAX x', 'COMPOUNDMIN 0',
  'COMPOUNDSYLMAX 3', 'COMPOUNDSYLMAX 0', 'CHECKCOMPOUNDPATTERN x', 'KEEPCASE kk', 'BAD b', 'NEEDAFFIX',
  'PFX A Y 1', 'PFX A 0 re . junk'}, {'word/AB', 'other/C', 'x/b'})
one('e4', {'SET UTF-8', 'RARE r', 'BAD b', 'KEEPCASE kk', 'PFX A Y 1', 'PFX A 0 re . junk', 'PFX A Y 1', 'PFX A 0 un .',
  'PFX b Y 1', 'PFX b 0 x .', 'SFX B Q 1 S', 'SFX B 0 s .', 'SFX B N 1', 'SFX B 0 t .', 'SFX C Y 1 trailing',
  'SFX C 0 z . - more', 'SFX G Y 1', 'SFX G 0 u . -', 'SFX K Y 1 S', 'SFX K 0 k .', 'SFX K N 1', 'SFX K 0 kk .', 'SFX H Y 1', 'COMPOUNDFORBIDFLAG F', 'COMPOUNDPERMITFLAG P',
  'REP x', 'REP a b junk', 'REPSAL', 'MAP x', 'MAP aba', 'MAP ca', 'SAL A B', 'SOFOFROM abc', 'BOGUS line', 'SET UTF-8',
  'SFX D Y', 'SFX E Y -3', 'SFX E 0 q .', 'MIDWORD', 'KEEPCASE', '# comment', '', '   ', 'SFX I Y 1',
  'SFX abcdefghijklmnopqrstuvwxyz Y 1', 'SFX J Y 1', 'SFX J 0 never .'}, {'word/AB', 'other/CG', 'x/b', 'y/IJ'})
one('e5', {'SET UTF-8', 'SFX B Y 2', 'SFX B 0 s [', 'SFX B 0 t [ab'}, {'word/B'})
record('e5_silent', function() return vim.fn.execute('mkspell! e5 e5', 'silent!') end)
vim.fn.writefile({'SET euc-jp', 'SFX A Y 1', 'SFX A 0 \255\255 .', 'SFX B Y 1', 'SFX B 0 s .'}, 'cv.aff', 'b')
vim.fn.writefile({'1', 'word/B', ''}, 'cv.dic', 'b')
build('cv', 'cv cv', {'cv.utf-8.spl'})
one('e2', {'SET UTF-8', 'FLAG num', 'RARE x', 'KEEPCASE 12x', 'SFX 5 Y 1', 'SFX 5 0 s .', 'COMPOUNDSYLMAX x',
  'COMPOUNDSYLMAX 4', 'SOFOTO abc', 'COMPOUNDRULE 5*7', 'COMPOUNDFLAG 9', 'SFX q Y 1', 'SFX 6 Y 1'}, {'a/5', 'b/9', 'c/5,7'})
one('e3', {'SET UTF-8', 'FLAG long', 'RARE r', 'SFX Aa Y 1', 'SFX Aa 0 s .', 'SOFOFROM abc', 'SOFOTO xyz', 'SAL A B'},
  {'a/Aa', 'b'})
one('en', {'SET no-such-encoding', 'SFX A Y 1', 'SFX A 0 s .'}, {'word/A'})
vim.fn.writefile({'SET ISO8859-1', 'MIDWORD \180', 'PFX A Y 1', 'PFX A 0 \233 .', 'SFX B Y 1', 'SFX B \233 \232s \233',
  'REP \233 e', 'MAP 1', 'MAP e\233\232'}, 'l1.aff', 'b')
vim.fn.writefile({'3', 'caf\233/B', 'na\239ve/A', 'plain/AB', ''}, 'l1.dic', 'b')
build('l1', 'l1 l1', {'l1.utf-8.spl'})
record('ascii_messages', function() return vim.fn.execute('mkspell! -ascii l1a l1') end)
record('ascii_bytes', function() return hex(raw('l1a.ascii.spl') or 'missing') end)

local many = {'SET UTF-8', 'FLAG num', 'PFXPOSTPONE'}
local mdic = {}
for i = 1, 260 do
  many[#many + 1] = ('PFX %d Y 1'):format(i); many[#many + 1] = ('PFX %d 0 p%d .'):format(i, i)
  mdic[#mdic + 1] = ('w%d/%d'):format(i, i)
end
one('mp', many, mdic)
many, mdic = {'SET UTF-8', 'FLAG num'}, {}
for chunk = 0, 5 do
  local rule = 'COMPOUNDRULE '
  for i = chunk * 50 + 1, chunk * 50 + 50 do rule = rule .. (i + 1000) .. ','; mdic[#mdic + 1] = ('c%d/%d'):format(i, i + 1000) end
  many[#many + 1] = rule .. '*'
end
local rule
one('mc', many, mdic)
many, mdic = {'SET UTF-8', 'FLAG num', 'PFXPOSTPONE'}, {}
rule = 'COMPOUNDRULE '
for i = 1, 200 do
  many[#many + 1] = ('PFX %d Y 1'):format(i); many[#many + 1] = ('PFX %d 0 p%d .'):format(i, i)
  if i <= 100 then rule = rule .. (i + 1000) .. ',' end
  mdic[#mdic + 1] = ('m%d/%d,%d'):format(i, i, 1000 + (i - 1) % 100 + 1)
end
many[#many + 1] = rule .. '+'
one('mb', many, mdic)

fixture('rg_AA', {'SET UTF-8', 'COMPOUNDFLAG c', 'COMPOUNDMIN 2', 'COMPOUNDWORDMAX 3', 'COMPOUNDSYLMAX 5', 'SYLLABLE aeiou',
  'MIDWORD \'', 'CHECKCOMPOUNDDUP', 'SOFOFROM abc', 'SOFOTO xyz', 'REP 1', 'REP a b', 'MAP 1', 'MAP ab', 'PFXPOSTPONE',
  'PFX A Y 1', 'PFX A 0 re .', 'COMMON one'}, {'one/cA', 'two/c', 'colour'})
fixture('rg_BB', {'SET UTF-8', 'COMPOUNDFLAG d', 'COMPOUNDMIN 3', 'COMPOUNDWORDMAX 4', 'COMPOUNDSYLMAX 6', 'SYLLABLE aeiouy',
  'MIDWORD -', 'CHECKCOMPOUNDREP', 'SOFOFROM abd', 'SOFOTO xyw', 'REP 1', 'REP c d', 'MAP 1', 'MAP cd', 'PFXPOSTPONE',
  'PFX B Y 1', 'PFX B 0 un .', 'COMMON two one'}, {'one/dB', 'three/d', 'color'})
build('regions', 'rg rg_AA rg_BB', {'rg.utf-8.spl', 'rg.utf-8.sug'})
record('missing_aff', function() return vim.fn.execute('mkspell! nx nosuchfile') end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
