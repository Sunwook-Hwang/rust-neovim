-- :mkspell output-name selection, argument checks, regions and the build/write/reload sequence.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  local text = vim.inspect({ok, value})
  text = text:gsub('[^%s"\']*/tmp[%w_]+/', '<cwd>/')
  report[#report + 1] = {label, hex(text)}
end
local function bytes(name)
  local f = io.open(name, 'rb'); if not f then return 'none' end
  local d = f:read('*a'); f:close()
  -- Blank the build time embedded in .spl and .sug files.
  local at = d:find('\15\0\0\0\0\8', 1, true)
  if at then d = d:sub(1, at + 5) .. ('\0'):rep(8) .. d:sub(at + 14) end
  if d:sub(1, 6) == 'VIMsug' then d = d:sub(1, 7) .. ('\0'):rep(8) .. d:sub(16) end
  return hex(d)
end
vim.o.encoding = 'utf-8'
vim.fn.writefile({'alpha', 'beta', 'caf\195\169', ''}, 'w1.txt', 'b')
vim.fn.writefile({'colour', 'alpha', ''}, 'xx_gb', 'b')
vim.fn.writefile({'color', 'alpha', ''}, 'xx_us', 'b')
vim.fn.writefile({'short', ''}, 'a_us', 'b')
vim.fn.writefile({'good', 'word/!', ''}, 'my.add', 'b')
vim.fn.writefile({'SET UTF-8', 'SAL a A', 'SAL b B', 'SAL l L', ''}, 'sg.aff', 'b')
vim.fn.writefile({'2', 'alba', 'bala', ''}, 'sg.dic', 'b')
vim.fn.writefile({'SET UTF-8', 'COMPOUNDFLAG c', 'NOBREAK', ''}, 'nb.aff', 'b')
vim.fn.writefile({'1', 'foo/c', ''}, 'nb.dic', 'b')
vim.fn.writefile({'SET UTF-8', 'BAD', ''}, 'nodic.aff', 'b')
vim.fn.writefile({'SET UTF-8', 'FLAG bogus', ''}, 'bad.aff', 'b')
vim.fn.writefile({'1', 'x', ''}, 'bad.dic', 'b')
vim.fn.mkdir('adir.utf-8.spl', 'p'); vim.fn.mkdir('sub', 'p')
local nine = {}
for i = 1, 9 do local n = ('r%d_a%s'):format(i, string.char(96 + i)); vim.fn.writefile({'w' .. i, ''}, n, 'b'); nine[i] = n end
for _, args in ipairs({'w1.txt', 'my.add', 'named w1.txt', 'explicit.spl w1.txt', 'sub/deep w1.txt', 'has_under w1.txt', 'sub_dir/x w1.txt',
  'reg xx_gb xx_us', 'reg2 xx_gb w1.txt', 'reg3 xx_gb a_us', 'reg4 xx_us xx_US', 'big ' .. table.concat(nine, ' '), 'adir w1.txt',
  '-ascii asc w1.txt', 'x.ascii.spl w1.txt', 'y.add.spl w1.txt', 'sgout sg', 'nbout nb', 'ndout nodic', 'badout bad', 'miss nosuchfile',
  'two w1.txt nosuchfile', 'sg', 'nosuchfile'}) do
  record('mkspell ' .. args, function()
    local out = vim.fn.execute('mkspell! ' .. args, 'silent!')
    return {out, vim.v.errmsg}
  end)
  vim.v.errmsg = ''
end
record('noforce', function() return {vim.fn.execute('mkspell named w1.txt', 'silent!'), vim.v.errmsg} end)
for _, name in ipairs(vim.fn.sort(vim.fn.glob('**/*.s[pu][lg]', false, true))) do
  if vim.fn.isdirectory(name) == 0 then record('file ' .. name, function() return bytes(name) end) end
end
record('listing', function() return vim.fn.sort(vim.fn.glob('**', false, true)) end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
