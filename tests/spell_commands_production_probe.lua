-- Spell command entry points: 'mkspellmem' validation, :mkspell arguments and :spell* word commands.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  local text = vim.inspect({ok, value})
  -- The scratch directory differs per run.
  for _, dir in ipairs({vim.fn.getcwd(), vim.fn.resolve(vim.fn.getcwd())}) do
    local from = text:find(dir, 1, true)
    while from do text = text:sub(1, from - 1) .. '<cwd>' .. text:sub(from + #dir); from = text:find(dir, 1, true) end
  end
  text = text:gsub('[^%s"\']*/tmp[%w_]+/', '<cwd>/'):gsub('[^%s"\']*/nvim%.[^/]+/[%w_]+/', '<tmp>/')
  report[#report + 1] = {label, hex(text)}
end
vim.o.encoding = 'utf-8'
for _, v in ipairs({'460000,2000,500', '100,16,10', '1,1,1', '100,5,10', '', 'x', '100', '100,', '100,16', '100,16,', '100,16,10x',
  '0,16,10', '100,0,10', '100,16,0', '16,100,10', '160,160,1', '159,160,1', ' 100,16,10', '100 ,16,10', '-1,2,3', '99999,99,9'}) do
  record('msm_' .. v, function() vim.cmd('set mkspellmem=' .. v); return vim.o.mkspellmem end)
end
vim.o.mkspellmem = '460000,2000,500'
vim.fn.writefile({'alpha', 'beta', 'caf\195\169', ''}, 'w1.txt', 'b')
vim.fn.writefile({'gamma', ''}, 'w 2.txt', 'b')
for _, args in ipairs({'w1.txt', '-ascii w1.txt', '-ascii   out w1.txt', '-asciiout w1.txt', 'o2 w1.txt w\\ 2.txt', '', 'nosuch*.txt', 'o3 w?.txt'}) do
  record('mkspell_' .. args, function() return vim.fn.execute('mkspell! ' .. args) end)
end
record('mkspell_noforce', function() return vim.fn.execute('mkspell w1.txt') end)
record('files', function() return vim.fn.glob('*', false, true) end)
vim.fn.mkdir('spell', 'p')
vim.cmd('silent mkspell! spell/zz w1.txt')
vim.o.runtimepath = vim.fn.getcwd(); vim.o.spelllang = 'zz'; vim.o.spell = true
vim.o.spellfile = vim.fn.getcwd() .. '/spell/zz.utf-8.add,' .. vim.fn.getcwd() .. '/spell/second.utf-8.add'
local function state(label)
  record(label, function()
    local out = {}
    for _, w in ipairs({'alpha', 'newword', 'wrongone', 'rareone', 'other', 'beta'}) do out[#out + 1] = vim.fn.spellbadword(w) end
    return {out, vim.fn.filereadable('spell/zz.utf-8.add') == 1 and vim.fn.readfile('spell/zz.utf-8.add') or 'none',
      vim.fn.filereadable('spell/second.utf-8.add') == 1 and vim.fn.readfile('spell/second.utf-8.add') or 'none'}
  end)
end
state('initial')
for _, cmd in ipairs({'spellgood newword', 'spellwrong wrongone', 'spellrare rareone', '2spellgood other', 'spellgood! tempword',
  'spellundo newword', 'spellwrong beta', 'spellundo! tempword', '3spellgood toofar', 'spellgood', 'spellundo nothere',
  'spellgood bad\1word'}) do
  record(cmd, function() return vim.fn.execute(cmd) end)
  state('after ' .. cmd)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
