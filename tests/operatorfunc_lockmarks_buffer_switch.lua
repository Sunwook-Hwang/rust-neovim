local api, fn = vim.api, vim.fn
local source = api.nvim_get_current_win()
api.nvim_set_current_line('first buffer words')
vim.cmd('new')
local destination = api.nvim_get_current_win()
api.nvim_set_current_line('other buffer words')
fn.setpos("'[", { 0, 1, 2, 0 })
fn.setpos("']", { 0, 1, 3, 0 })
api.nvim_set_current_win(source)
fn.setpos("'[", { 0, 1, 4, 0 })
fn.setpos("']", { 0, 1, 5, 0 })

_G.SwitchOperatorWindow = function() api.nvim_set_current_win(destination) end
vim.go.operatorfunc = 'v:lua.SwitchOperatorWindow'
api.nvim_win_set_cursor(0, { 1, 6 })
vim.cmd('lockmarks normal! g@iw')

assert(api.nvim_get_current_win() == destination)
assert(fn.col("'[") == 4 and fn.col("']") == 5,
  'lockmarks should restore the saved operator marks in the buffer active after the callback')
api.nvim_set_current_win(source)
assert(fn.col("'[") == 7 and fn.col("']") == 12)
