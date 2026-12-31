-- Exercise identifier search, tag lookup, and K with a controlled keyword program.
local rows = {}
local function normal(keys)
  vim.cmd.normal({ bang = true, args = { vim.keycode(keys) } })
end
local function reset(lines, line, col)
  vim.cmd('enew! | setlocal buftype= | set wrapscan hidden')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.api.nvim_win_set_cursor(0, { line, col })
  vim.fn.histdel('search')
  vim.fn.setreg('/', 'sentinel')
  vim.v.errmsg = ''
end

for _, magic in ipairs({ true, false }) do
  vim.o.magic = magic
  for _, word in ipairs({ 'name', '界', 'é', 'a.b', 'a~b', 'a?b', 'a/b', 'a[b', 'a$b', [[a\b]] }) do
    for _, key in ipairs({ '*', '#', 'g*', 'g#', '2*', 'y#' }) do
      reset({ word, 'x' .. word, word, word .. 's', word }, 3, 0)
      vim.opt_local.iskeyword:append({ '.', '~', '?', '/', '[', '$', '92' })
      vim.o.ignorecase = true
      vim.o.smartcase = true
      normal(key)
      rows[#rows + 1] = { magic, word, key, vim.fn.getcurpos(), vim.fn.getpos("''"),
                           vim.fn.getreg('/'), vim.fn.histget('search', -1), vim.v.searchforward }
    end
  end
end

local captured
vim.api.nvim_create_user_command('KeywordRecord', function(o) captured = o.fargs end, { nargs = '*' })
for _, case in ipairs({
  { 'alpha beta', 'K', { 'alpha' } }, { 'alpha beta', '7K', { '7', 'alpha' } },
  { 'alpha beta', 'v$K', { 'alpha beta' } }, { '--opt', 'v$K', { '--opt' } },
  { 'a|b', 'v$K', { [[a\|b]] } }, { '  ', 'v$K', { '  ' } }, { '界', 'K', { '界' } },
}) do
  reset({ case[1] }, 1, 0)
  vim.bo.keywordprg = ':KeywordRecord'
  captured = false
  normal(case[2])
  assert(vim.deep_equal(captured, case[3]), vim.inspect({ case, captured }))
  rows[#rows + 1] = { case[1], case[2], captured }
end

reset({ '---' }, 1, 0)
vim.bo.keywordprg = '/bin/echo'
local ok, err = pcall(normal, 'v$K')
assert(not ok and tostring(err):find('E349:', 1, true), tostring(err))
rows[#rows + 1] = { 'dashes', ok, vim.fn.tabpagenr('$') }

-- Use a known local executable and inspect the PTY output after it exits.
reset({ '--needle' }, 1, 0)
vim.bo.keywordprg = '/bin/echo'
normal('v$K')
assert(vim.fn.tabpagenr('$') == 2 and vim.bo.buftype == 'terminal')
assert(vim.wait(5000, function() return vim.fn.getline(1) == 'needle' end))
rows[#rows + 1] = { 'external', vim.fn.getline(1), vim.fn.maparg('<Esc>', 't') }
vim.cmd('tabclose!')

vim.fn.mkdir('fixture/doc', 'p')
vim.fn.writefile({ '*fixturetopic*', 'An isolated help topic.' }, 'fixture/doc/topic.txt')
vim.cmd('helptags fixture/doc')
vim.opt.runtimepath:prepend(vim.fn.getcwd() .. '/fixture')
for _, program in ipairs({ ':he', ':help', ':help!' }) do
  reset({ 'fixturetopic' }, 1, 0)
  vim.bo.keywordprg = program
  normal('K')
  assert(vim.bo.buftype == 'help', program)
  rows[#rows + 1] = { program, vim.fn.expand('%:t'), vim.fn.getcurpos() }
  vim.cmd('close')
end

vim.fn.writefile({ 'first', 'keyword', 'last' }, 'definition.txt')
vim.fn.writefile({ 'keyword\tdefinition.txt\t2' }, 'tags')
for _, key in ipairs({ '<C-]>', 'g<C-]>', 'g]', '1<C-]>', 'v$<C-]>' }) do
  reset({ 'keyword' }, 1, 0)
  vim.bo.tags = './tags,tags'
  normal(key)
  if key == 'g]' then
    assert(vim.fn.expand('%:t') == '', key) -- A headless tselect prompt cancels on EOF.
  else
    assert(vim.fn.expand('%:t') == 'definition.txt' and vim.fn.line('.') == 2, key)
  end
  rows[#rows + 1] = { key, vim.fn.expand('%:t'), vim.fn.getcurpos() }
  vim.cmd('silent! bwipeout! definition.txt')
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
