local api, fn = vim.api, vim.fn
local editing = api.nvim_get_current_win()
vim.cmd('new')
local preview = api.nvim_get_current_win()
vim.wo.previewwindow = true
api.nvim_win_set_height(preview, 16)
api.nvim_set_current_win(editing)
vim.opt.completeopt = { 'menuone', 'noselect' }

local items = vim.tbl_map(function(i) return 'entry' .. i end, fn.range(1, 30))
local popup
vim.keymap.set('i', '<F2>', function() fn.complete(1, items) end)
vim.keymap.set('i', '<F3>', function() popup = fn.pum_getpos() end)
vim.cmd('redraw!')
local keys = api.nvim_replace_termcodes('i<F2><F3><Esc>', true, false, true)
api.nvim_feedkeys(keys, 'xt', false)

assert(popup and popup.height > 0, 'completion menu must be visible')
local preview_end = api.nvim_win_get_position(preview)[1] + api.nvim_win_get_height(preview)
assert(popup.row >= preview_end, 'completion menu overlaps the preview window')
