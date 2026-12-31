local rows = {}
local directory = assert(os.getenv('REOVIM_FIXTURE'))
vim.o.swapfile = false
vim.o.shadafile = 'NONE'
vim.o.modeline = false
vim.g.Session_opens_string = 'a\n\r\\"é é'
vim.g.Session_opens_number = -123
vim.g.Session_opens_float = -1.25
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
  vim.cmd('arglocal')
  vim.cmd('args ' .. vim.fn.fnameescape(directory .. '/arg one') .. ' ' .. vim.fn.fnameescape(directory .. '/arg=two'))
  vim.cmd('silent! edit! ' .. vim.fn.fnameescape(directory .. '/source é ' .. case))
  vim.cmd('vsplit')
  vim.cmd('split')
  vim.cmd('resize 5')
  vim.cmd('vertical resize 23')
  vim.api.nvim_win_set_cursor(0, {2, 3})
  if case % 2 == 0 then vim.cmd('normal! $') end
  if case == 3 then
    vim.cmd('vnew')
    vim.bo.buftype = 'nofile'
    vim.api.nvim_buf_set_name(0, directory .. '/scratch ' .. case)
  elseif case == 4 then
    vim.bo.buftype = 'help'
  elseif case == 5 then
    local buffer = vim.api.nvim_create_buf(false, true)
    vim.api.nvim_open_win(buffer, false, {relative='editor', row=1, col=1, width=10, height=2, style='minimal'})
  elseif case == 6 then
    vim.cmd('tabnew')
    vim.api.nvim_buf_set_name(0, directory .. '/other é')
  end
  for index, options in ipairs({'blank,help,terminal,winsize,curdir,tabpages,options,folds,globals,resize,buffers', 'curdir,tabpages', 'blank,help,terminal,curdir,tabpages'}) do
    vim.o.sessionoptions = options
    local path = directory .. '/session-' .. case .. '-' .. index
    capture('mksession! ' .. vim.fn.fnameescape(path), path)
  end
  vim.o.viewoptions = case % 2 == 0 and 'cursor,curdir,options,folds' or 'cursor,curdir'
  vim.o.viewdir = directory .. '/view directory'
  vim.fn.mkdir(vim.o.viewdir, 'p')
  local ok, result = pcall(vim.api.nvim_exec2, 'mkview! 2', {output=true})
  assert(ok, tostring(result))
  local files = vim.fn.glob(vim.o.viewdir .. '/*', false, true)
  local written = {}
  for _, file in ipairs(files) do written[#written + 1] = {name=file, bytes=vim.fn.readfile(file, 'b')} end
  rows[#rows + 1] = {generated_views=written}
  -- Source only a controlled tiny file through :loadview, without restoring a session.
  for _, file in ipairs(files) do vim.fn.writefile({'let g:session_path_probe = 42'}, file) end
  local loaded, load_result = pcall(vim.api.nvim_exec2, 'loadview 2', {output=true})
  assert(loaded, tostring(load_result))
  assert(vim.g.session_path_probe == 42)
  rows[#rows + 1] = {loaded=vim.g.session_path_probe, output=load_result.output}
  local missing, missing_error = pcall(vim.api.nvim_exec2, 'loadview 9', {output=true})
  assert(not missing)
  rows[#rows + 1] = {missing_view=missing_error}

  local path = directory .. '/view-' .. case
  capture('mkview! ' .. vim.fn.fnameescape(path), path)
end
local posts = 0
vim.api.nvim_create_autocmd('SessionWritePost', {callback=function() posts = posts + 1 end})
for _, command in ipairs({'mkvimrc', 'mkexrc'}) do
  local path = directory .. '/' .. command
  for _, request in ipairs({command .. '! ' .. vim.fn.fnameescape(path), command .. ' ' .. vim.fn.fnameescape(path), command .. '! ' .. vim.fn.fnameescape(directory .. '/missing/' .. command)}) do
    local before = posts
    local ok, result = pcall(vim.api.nvim_exec2, request, {output=true})
    rows[#rows + 1] = {command=request, ok=ok, result=ok and result.output or result, posts=posts-before, bytes=vim.fn.readfile(path, 'b')}
  end
  local default = command == 'mkvimrc' and '.nvimrc' or '.exrc'
  capture(command .. '!', default)
end
vim.fn.writefile({vim.json.encode(rows)}, assert(os.getenv('REOVIM_REPORT')))
vim.cmd('qa!')
