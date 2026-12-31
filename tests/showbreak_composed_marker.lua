local marker = '✍🏻'
assert(vim.fn.strdisplaywidth(marker) == 1)
local ok, err = pcall(vim.api.nvim_set_option_value, 'showbreak', marker, { scope = 'local' })
assert(ok, err)
assert(vim.wo.showbreak == marker)

local wide, wide_err = pcall(vim.api.nvim_set_option_value, 'showbreak', '界', { scope = 'local' })
assert(not wide and wide_err:find('E595', 1, true), tostring(wide_err))
assert(vim.wo.showbreak == marker)
