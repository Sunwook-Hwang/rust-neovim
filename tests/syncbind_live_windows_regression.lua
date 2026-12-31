local lines = {}
for i = 1, 120 do lines[i] = tostring(i) end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.o.scrolloff = 0
local original = vim.api.nvim_get_current_win()
vim.cmd('vsplit')
local bound = vim.api.nvim_get_current_win()
vim.cmd('normal! 50Gzt')
vim.wo.scrollbind = true
vim.api.nvim_set_current_win(original)
vim.cmd('redraw!')
local function topline()
  return vim.fn.getwininfo(bound)[1].topline
end
assert(topline() == 50)
vim.cmd('syncbind')
vim.cmd('redraw!')
assert(topline() == 1, 'expected scrollbound split to return to line 1, got ' .. topline())
