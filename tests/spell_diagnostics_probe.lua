-- Run in editors built with -DSPELL_PRINTTREE -DSUGGEST_PROFILE; compare stdout byte-for-byte.
-- Pass "normal" to compare ordinary builds with both diagnostics disabled.
local dir = vim.fn.tempname()
vim.fn.mkdir(dir .. '/spell', 'p')
assert(vim.fn.chdir(dir))
if arg[1] == 'normal' then
  vim.o.runtimepath = dir
  vim.fn.writefile({'bat', 'cat', 'bats', 'cats', 'café'}, 'words.txt')
  local output = vim.fn.execute('mkspell! spell/zz words.txt')
  assert(not output:find('Added "', 1, true) and not output:find(' -> ', 1, true))
  vim.o.spelllang = 'zz'
  vim.o.spell = true
  local suggestions = vim.fn.spellsuggest('kat', 3)
  assert(#suggestions > 0 and vim.fn.filereadable('suggestprof') == 0)
  io.stdout:write(vim.mpack.encode({output, suggestions, vim.fn.readfile('spell/zz.utf-8.spl', 'b')}))
  return
end
vim.fn.writefile({
  'SET UTF-8', 'PFXPOSTPONE', 'PFX A Y 1', 'PFX A 0 re .',
  'REP 1', 'REP f ph',
  'SOFOFROM abcdefghijklmnopqrstuvwxyz', 'SOFOTO abcdefghijklmnopqrstuvwxyz',
}, 'zz.aff')
vim.fn.writefile({'9', 'bat', 'bats', 'cat', 'cats', 'cut', 'phone/A', 'photo', 'café', 'Café'}, 'zz.dic')
local tree = vim.fn.execute('mkspell! spell/zz zz')
assert(tree:find('Added "bat"', 1, true))
assert(tree:match('%(%d+%)'), 'missing shared subtree reference')
vim.fn.writefile({string.rep('x', 210)}, 'deep.txt')
local deep = vim.fn.execute('mkspell! deep deep.txt')
assert(deep:find(string.rep(' x -> ', 210), 1, true), 'long word truncated')
vim.o.runtimepath = dir
vim.o.spelllang = 'zz'
vim.o.spell = true
vim.o.spellsuggest = 'best,timeout:-1'
local suggestions = {}
for _, word in ipairs({'kat', 'bast', 'fone', 'rephnoe'}) do
  suggestions[#suggestions + 1] = vim.fn.spellsuggest(word, 4)
end
local profile = vim.fn.readfile('suggestprof')
assert(#profile > 0 and #profile % 20 == 0)
local walks, sound = {}, false
for i = 1, #profile, 20 do
  assert(profile[i] == '-----------------------')
  local name = assert(profile[i + 1]:match('^(%l[%l_]+):%s+%d+%.%d%d%d%d%d%d$'))
  assert(name == 'try_change' or name == 'soundalike')
  sound = sound or name == 'soundalike'
  local counts = {}
  for j = 0, 17 do
    local state, count = profile[i + 2 + j]:match('^(%d+):%s+%d+%.%d%d%d%d%d%d %((%d+)%)$')
    assert(tonumber(state) == j and count)
    counts[#counts + 1] = tonumber(count)
  end
  assert(counts[1] > 0)
  walks[#walks + 1] = {name, counts}
end
assert(sound, 'soundfolded search missing')
assert(vim.fn.delete('suggestprof') == 0)
assert(vim.fn.mkdir('suggestprof') == 1)
assert(vim.deep_equal(suggestions[1], vim.fn.spellsuggest('kat', 4)))
io.stdout:write(vim.mpack.encode({tree, deep, suggestions, walks}))
