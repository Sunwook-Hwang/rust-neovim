local api = vim.api
api.nvim_buf_set_lines(0, 0, -1, false, vim.tbl_map(tostring, vim.fn.range(1, 30)))
local drawn = {}
api.nvim_set_decoration_provider(api.nvim_create_namespace('delete-redraw'), {
  on_line = function(_, _, _, row) drawn[row] = true end,
})
vim.cmd('redraw!')
drawn = {}

vim.cmd('normal! 4GrX')
vim.cmd('2,4delete _')
vim.cmd('redraw')

assert(api.nvim_buf_get_lines(0, 1, 2, false)[1] == '5')
assert(drawn[1], 'the first line at the deletion boundary should be redrawn')
assert(not drawn[2] and not drawn[3], 'deleting the pending edit should shrink its redraw range')
