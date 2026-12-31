local api = vim.api
local original = api.nvim_get_current_win()
api.nvim_buf_set_lines(0, 0, -1, false, vim.tbl_map(tostring, vim.fn.range(1, 99)))
vim.cmd('let &undolevels = &undolevels')
vim.cmd('split')
local top = api.nvim_get_current_win()
vim.wo.conceallevel = 2

local top_row_redrawn = false
api.nvim_set_decoration_provider(api.nvim_create_namespace('undo-redraw'), {
  on_line = function(_, win, _, row)
    if win == top and row == 0 then
      top_row_redrawn = true
    end
  end,
})
api.nvim_set_current_win(original)
api.nvim_win_set_cursor(0, { 60, 0 })
vim.cmd('redraw!')
vim.cmd('normal! Ahi')
vim.cmd('redraw')
top_row_redrawn = false

vim.cmd('undo')
vim.cmd('redraw')
assert(api.nvim_get_current_line() == '60')
assert(top_row_redrawn, 'undo should redraw the split displaying concealed text')
