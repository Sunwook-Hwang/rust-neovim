local api = vim.api
local original = api.nvim_get_current_win()
api.nvim_buf_set_lines(0, 0, -1, false, { 'first', 'next' })
vim.cmd('new')
local target = api.nvim_get_current_win()
api.nvim_buf_set_lines(0, 0, -1, false, { 'alpha', 'bravo', 'charlie', 'delta' })
api.nvim_win_set_cursor(target, { 3, 0 })

api.nvim_set_current_win(original)
api.nvim_win_set_cursor(original, { 1, 0 })
vim.bo.modified = false
vim.bo.readonly = true
api.nvim_create_autocmd('FileChangedRO', {
  once = true,
  callback = function() api.nvim_set_current_win(target) end,
})
vim.cmd('normal! J')
local lines = api.nvim_buf_get_lines(0, 0, -1, false)
assert(vim.deep_equal(lines, { 'alpha', 'bravo', 'charlie delta' }), vim.inspect(lines))
