local rows = {}
local function normal(keys)
  vim.cmd.normal({ bang = true, args = { vim.keycode(keys) } })
end
local lines = {
  '#define token 1', '#if ONE', 'class Test {', '  void first() {',
  '    if (token) {', '      call(token);', '    }', '  }',
  '  /* comment', '   * token */', '  void second() {', '    token++;',
  '  }', '}', '#else', '#endif', '', '{', '  token', '}', 'token',
}
for _, start in ipairs({ 1, 3, 5, 6, 9, 10, 12, 14, 17, 19, 21 }) do
  for _, key in ipairs({
    '[m', ']m', '[M', ']M', '2[m', '3]m', '2[M', '3]M', '[{', ']}', '[(', '])',
    '[*', ']/', '[#', ']#', '[[', '[]', '][', ']]', '2]]', 'y[m', 'y]}',
    ']x', "['", "]'", '[`', '2]`', '[p', ']P', '[z', ']z', '[c', ']c',
    '[i', ']I', '[d', ']<C-D>', '[<Tab>', ']s', '[r', ']S',
  }) do
    vim.cmd('enew! | setlocal foldmethod=manual foldenable nospell')
    vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
    vim.cmd('4,8fold | 4foldopen')
    vim.fn.setpos("'a", {0, 3, 2, 0})
    vim.fn.setpos("'b", {0, 13, 3, 0})
    vim.fn.setreg('"', { '    token' }, 'V')
    vim.api.nvim_win_set_cursor(0, {start, math.max(0, (lines[start]:find('token') or 1) - 1)})
    vim.v.errmsg = ''
    local ok, err = pcall(normal,key)
    rows[#rows + 1] = {start, key, ok, not ok and tostring(err):match('E%d+:') or '',
                       vim.fn.getcurpos(), vim.fn.getpos("''"), vim.fn.getreg('"'),
                       vim.api.nvim_buf_get_lines(0, 0, -1, false)}
  end
end

vim.cmd('enew! | set hidden')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two', 'three', 'four', 'five' })
vim.cmd('diffthis | vnew')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'TWO', 'three', 'four', 'FIVE' })
vim.cmd('diffthis | diffupdate | setlocal nofoldenable')
for _, case in ipairs({ { 1, ']c', 2 }, { 5, '[c', 2 }, { 1, '2]c', 5 } }) do
  vim.api.nvim_win_set_cursor(0, { case[1], 0 })
  normal(case[2])
  assert(vim.fn.line('.') == case[3], vim.inspect(case))
  rows[#rows + 1] = { case, vim.fn.getcurpos() }
end
vim.cmd('diffoff! | only!')

vim.cmd('enew! | setlocal spellfile=./words.add,./more.add spelllang=en')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'zzqword sample', 'spaced text' })
for _, spell in ipairs({false, true}) do
  vim.wo.spell = spell
  for _, key in ipairs({ 'zg', 'zug', 'zw', 'zuw', '2zg', '2zug', 'zG', 'zuG', 'zW', 'zuW',
                          'v$zg', 'v$zug', 'vjzg', 'zux', 'dzg' }) do
    vim.api.nvim_win_set_cursor(0,{1,0})
    local ok, err = pcall(normal,key)
    local function words(path)
      return vim.fn.filereadable(path) == 1 and vim.fn.readfile(path) or {}
    end
    if key == 'zg' then assert(vim.tbl_contains(words('words.add'), 'zzqword')) end
    rows[#rows + 1] = {spell,key,ok,not ok and tostring(err):match('E%d+:') or '',
                        vim.fn.getcurpos(),words('words.add'),words('more.add'),vim.fn.spellbadword('zzqword')}
    normal('<Esc>')
  end
end
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
