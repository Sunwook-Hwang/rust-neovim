local report = {}
local function check(label, cmd, expected)
  local ok, error = pcall(vim.cmd, cmd)
  local code = ok and 'success' or tostring(error):match('E%d+')
  assert(code == expected, label .. ': ' .. tostring(error))
  report[#report + 1] = {label, code, vim.bo.modified}
end

vim.o.swapfile = false
vim.o.backup = false
vim.o.writebackup = false
vim.api.nvim_buf_set_lines(0, 0, -1, false, {'edited'})
assert(vim.fn.mkdir('directory') == 1)
check('directory destination', 'write! directory', 'E502')
check('missing parent', 'write missing/file', 'E212')
vim.bo.fileencoding = 'no-such-encoding'
check('unavailable conversion', 'write incompatible', 'E213')
vim.bo.fileencoding = 'utf-8'
check('successful retry', 'write saved', 'success')
assert(vim.fn.readfile('saved')[1] == 'edited')
vim.fn.writefile({vim.json.encode(report)}, assert(os.getenv('REOVIM_REPORT')))
