local api, fn = vim.api, vim.fn
local bottom = api.nvim_get_current_win()
api.nvim_buf_set_lines(0, 0, -1, false, { 'abcdef' })
vim.cmd('diffthis')
vim.cmd('new')
local top = api.nvim_get_current_win()
api.nvim_buf_set_lines(0, 0, -1, false, { 'abcXXf' })
vim.cmd('diffthis')
vim.cmd('diffupdate')
api.nvim_set_current_win(bottom)
api.nvim_win_set_cursor(0, { 1, 3 })
vim.cmd('redraw!')

local pos = fn.screenpos(top, 1, 4)
local function attr(offset)
  return fn.screenattr(pos.row, pos.col + offset)
end
assert(attr(0) == attr(1) and attr(-1) ~= attr(0))
vim.cmd('normal! rX')
vim.cmd('redraw')
assert(attr(0) == attr(-1) and attr(0) ~= attr(1),
  'matching the first X should narrow the highlighted range in the other diff window')
