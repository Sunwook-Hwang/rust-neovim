vim.o.spelllang = 'en'
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'helo' })
local source = vim.api.nvim_get_current_win()
vim.cmd('vnew')
local target = vim.api.nvim_get_current_win()
local target_buf = vim.api.nvim_get_current_buf()
vim.api.nvim_buf_set_lines(target_buf, 0, -1, false, { 'first', 'second', 'third' })
vim.api.nvim_win_set_cursor(target, { 2, 0 })
vim.api.nvim_set_current_win(source)
vim.wo.spell = true

_G.ChooseSpelling = function()
  vim.api.nvim_set_current_win(target)
  return { { 'Hello', 1 } }
end
vim.o.spellsuggest = 'expr:v:lua.ChooseSpelling()'
vim.cmd('normal! 1z=')

local lines = vim.api.nvim_buf_get_lines(target_buf, 0, -1, false)
assert(vim.deep_equal(lines, { 'first', 'Hello', 'third' }), vim.inspect(lines))
