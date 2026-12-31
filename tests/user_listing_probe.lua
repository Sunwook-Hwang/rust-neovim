local rows = {}
vim.cmd([=[command! -bang -bar -register -nargs=* -range=% RustListAlpha echo <args>]=])
vim.cmd([=[command! -nargs=1 -count=17 -complete=buffer RustListBeta echo <args>]=])
vim.cmd([=[command! -nargs=? -addr=buffers -range RustListAddress echo <args>]=])
vim.cmd([=[command! -buffer -nargs=+ RustListLocal echo <args>]=])
vim.cmd([=[command! RustListNameThatIsLongerThanTheNameColumn echo 'long']=])
vim.api.nvim_create_user_command('RustListLua', function() end, { desc = 'Lua description', nargs = '*', complete = 'buffer' })
vim.api.nvim_create_user_command('RustListEmpty', function() end, {})
for _, input in ipairs({
  'command RustList', 'command RustListAlpha', 'command RustListBeta',
  'command RustListAddress', 'command RustListLocal', 'command RustListLua',
  'command RustListEmpty', 'command RustListNameThatIsLongerThanTheNameColumn',
  'command RustListMissing', 'filter /Beta/ command RustList',
  'filter! /Beta/ command RustList', 'verbose command RustList',
}) do
  local ok, result = pcall(vim.api.nvim_exec2, input, { output = true })
  rows[#rows + 1] = { input = input, ok = ok, result = result }
end
vim.cmd('comclear')
local ok, result = pcall(vim.api.nvim_exec2, 'command', { output = true })
rows[#rows + 1] = { input = 'command after clear', ok = ok, result = result }
local file = assert(io.open(os.getenv('REOVIM_REPORT'), 'w'))
file:write(vim.json.encode(rows)); file:close()
vim.cmd('qa!')
