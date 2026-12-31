local rows = {}
local directory = assert(os.getenv('REOVIM_FIXTURE'))
vim.o.swapfile = false
vim.o.shadafile = 'NONE'
vim.o.modeline = false
local function capture(command, path)
  local ok, result = pcall(vim.api.nvim_exec2, command, {output=true})
  assert(ok, command .. ': ' .. tostring(result))
  rows[#rows + 1] = {command=command, output=result.output, bytes=vim.fn.readfile(path, 'b')}
end
for case = 1, 6 do
  vim.cmd('silent! only!')
  vim.cmd('silent! tabonly!')
  vim.cmd('enew!')
  vim.api.nvim_buf_set_name(0, directory .. '/source é ' .. case)
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'first', 'é second line', 'last'})
  vim.bo.modified = false
  vim.cmd('vsplit')
  vim.cmd('split')
  vim.cmd('resize 5')
  vim.cmd('vertical resize 23')
  vim.api.nvim_win_set_cursor(0, {2, 3})
  if case % 2 == 0 then vim.cmd('normal! $') end
  if case == 3 then
    vim.cmd('vnew')
    vim.bo.buftype = 'nofile'
  elseif case == 4 then
    vim.bo.buftype = 'help'
  elseif case == 5 then
    local buffer = vim.api.nvim_create_buf(false, true)
    vim.api.nvim_open_win(buffer, false, {relative='editor', row=1, col=1, width=10, height=2, style='minimal'})
  elseif case == 6 then
    vim.cmd('tabnew')
    vim.api.nvim_buf_set_name(0, directory .. '/other é')
  end
  for index, options in ipairs({'blank,help,terminal,winsize,curdir,tabpages', 'curdir,tabpages', 'blank,help,terminal,curdir,tabpages'}) do
    vim.o.sessionoptions = options
    local path = directory .. '/session-' .. case .. '-' .. index
    capture('mksession! ' .. vim.fn.fnameescape(path), path)
  end
  vim.o.viewoptions = 'cursor,curdir'
  local path = directory .. '/view-' .. case
  capture('mkview! ' .. vim.fn.fnameescape(path), path)
end
vim.fn.writefile({vim.json.encode(rows)}, assert(os.getenv('REOVIM_REPORT')))
vim.cmd('qa!')
