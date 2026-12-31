local rows = {}
local function probe(input)
  local ok, result = pcall(vim.fn.getcompletion, input, 'cmdline')
  rows[#rows + 1] = { input = input, ok = ok, result = result }
end
vim.api.nvim_create_user_command('RustCtxAlpha', function() end, { nargs = '*', complete = 'buffer' })
vim.api.nvim_create_user_command('RustCtxAlpha2', function() end, { nargs = '*' })
vim.api.nvim_create_user_command('RustCtxBeta', function() end, { nargs = '*', complete = function() return { 'one', 'two' } end })
vim.api.nvim_buf_create_user_command(0, 'RustCtxAlpine', function() end, { nargs = '*', complete = 'command' })
vim.api.nvim_buf_create_user_command(0, 'RustCtxBeta', function() end, { nargs = '*', complete = 'buffer' })
for _, input in ipairs({
  'command -', 'command -nargs=', 'command -complete=', 'command -addr=',
  'command -c=fi', 'command -unknown=', 'command -nargs=* RustCtx',
  'command -bang RustCtxNew echo ', 'RustCtx', 'RustCtxA ', 'RustCtxAl ',
  'RustCtxAlpha ', 'RustCtxAlpha2 ', 'RustCtxAlpha23 ', 'RustCtxBeta ',
  'RustCtxBeta foo\\ bar', 'RustCtxBeta 한글 ', 'RustCtxBeta é ',
  'RustCtxAlpine ec', 'RustCtxUnknown ',
}) do probe(input) end
vim.api.nvim_buf_del_user_command(0, 'RustCtxBeta')
probe('RustCtxBeta ')
probe('RustCtxBeta t')
vim.api.nvim_buf_del_user_command(0, 'RustCtxAlpine')
probe('RustCtxAl ')
local file = assert(io.open(os.getenv('REOVIM_REPORT'), 'w'))
file:write(vim.json.encode(rows)); file:close()
vim.cmd('qa!')
