local api = vim.api
api.nvim_buf_set_lines(0, 0, -1, false, { 'abcde' })
vim.cmd('split')
api.nvim_win_set_cursor(0, { 1, 4 })
vim.cmd('redraw!')
assert(vim.fn.wincol() == 5)

local ns = api.nvim_create_namespace('inline-column')
api.nvim_buf_set_extmark(0, ns, 0, 1, {
  virt_text = { { 'marked' } },
  virt_text_pos = 'inline',
})
local col = vim.fn.wincol()
assert(col == 11, ('inline virtual text should move the window column to 11, got %d'):format(col))
