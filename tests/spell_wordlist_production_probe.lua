-- zg/zw/zug-style word-list edits and the automatic 'spellfile' name.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  local text = vim.inspect({ok, value})
  text = text:gsub('[^%s"\']*/tmp[%w_]+/', '<cwd>/'):gsub('[^%s"\']*/nvim%.[^/]+/[%w_]+/', '<tmp>/')
  report[#report + 1] = {label, hex(text)}
end
local cwd = vim.fn.getcwd()
vim.o.encoding = 'utf-8'
vim.env.XDG_DATA_HOME = cwd .. '/xdg'
vim.fn.writefile({'alpha', 'beta', ''}, 'w1.txt', 'b')
vim.fn.mkdir('spell', 'p'); vim.fn.mkdir('other/spell', 'p')
vim.cmd('silent mkspell! spell/zz w1.txt')
vim.cmd('silent mkspell! -ascii spell/aa w1.txt')
vim.cmd('silent mkspell! other/spell/pp w1.txt')
vim.o.runtimepath = cwd; vim.o.spell = true
local function files()
  local out = {}
  for _, name in ipairs(vim.fn.sort(vim.fn.glob('**/*.add', false, true))) do out[name] = vim.fn.readfile(name) end
  return out
end
local function run(label, cmd)
  record(label, function()
    local out = vim.fn.execute(cmd, 'silent!')
    local err = vim.v.errmsg; vim.v.errmsg = ''
    return {out, err, vim.o.spellfile, files(), vim.fn.spellbadword('alpha newone wrongone alphax')}
  end)
end
-- Automatic 'spellfile' names.
run('auto_empty_lang', 'set spelllang= spellfile= | spellgood newone')
run('auto_plain', 'set spelllang=zz spellfile= | spellgood newone')
run('auto_region', 'set spelllang=zz_us spellfile= | spellgood regword')
run('auto_ascii', 'set spelllang=aa spellfile= | spellgood asciiword')
run('auto_path', 'set spelllang=' .. cwd .. '/other/spell/pp.utf-8.spl spellfile= | spellgood pathword')
run('auto_two', 'set spelllang=zz,aa spellfile= | spellwrong wrongone')
run('auto_internal', 'set spelllang=zz spellfile= | spellgood! tempone')
record('auto_internal_spf', function() return vim.o.spellfile end)
-- Explicit lists.
vim.o.spelllang = 'zz'
vim.o.spellfile = cwd .. '/spell/zz.utf-8.add,' .. cwd .. '/newdir/deep.utf-8.add,' .. cwd .. '/no/such/dir/x.utf-8.add'
for i, cmd in ipairs({'spellgood alphax', 'spellgood alpha', 'spellwrong alpha', 'spellundo alpha', 'spellundo alpha', 'spellrare alphax',
  'spellwrong alphax', 'spellgood with/flag', 'spellundo with', 'spellundo with/flag', '2spellgood second', '3spellgood third',
  '4spellgood fourth', '2spellundo second', '2spellundo nothere', 'spellundo! nothing', 'spellwrong! alpha', 'spellundo! alpha',
  'spellgood two words', 'spellgood  ', 'spellgood a\tb', 'spellgood caf\195\169', 'spellundo caf\195\169', 'spellgood ' .. ('x'):rep(300),
  'spellundo ' .. ('x'):rep(300)}) do
  run(('list%02d %s'):format(i, cmd:sub(1, 30)), cmd)
end
-- The spell file is loaded in a buffer.
run('buffer_clean', 'edit spell/zz.utf-8.add | spellgood frombuf | echo line("$") getline("$")')
run('buffer_changed', 'call setline(1, "edited") | spellgood blocked')
run('buffer_changed_internal', 'spellgood! viainternal')
run('buffer_wiped', 'bwipe! | spellgood afterwipe')
-- Normal-mode commands go through the same function.
vim.cmd('enew!'); vim.fn.setline(1, {'alpha zebra quokka'})
run('zg', 'normal! wzg')
run('zw', 'normal! wzw')
run('zug', 'normal! 0wzug')
run('zG', 'normal! 0wzG')
run('2zg', 'normal! 0w2zg')
run('visual_zg', 'normal! 0vezg')
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
