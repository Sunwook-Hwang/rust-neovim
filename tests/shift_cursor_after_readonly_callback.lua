local api = vim.api
local initial = api.nvim_get_current_win()
api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two', 'three' })
vim.cmd('new')
local target = api.nvim_get_current_win()
api.nvim_buf_set_lines(0, 0, -1, false, { 'alpha', 'beta', 'gamma' })
vim.bo.shiftwidth = 2
vim.bo.expandtab = true
api.nvim_win_set_cursor(0, { 2, 0 })

api.nvim_set_current_win(initial)
api.nvim_win_set_cursor(0, { 2, 0 })
vim.bo.modified = false
vim.bo.readonly = true
api.nvim_create_autocmd('FileChangedRO', {
  once = true,
  callback = function() api.nvim_set_current_win(target) end,
})
vim.cmd('normal! 2>>')
assert(api.nvim_get_current_win() == target)
local lines = api.nvim_buf_get_lines(0, 0, -1, false)
assert(vim.deep_equal(lines, { 'alpha', '  beta', '  gamma' }), vim.inspect(lines))
