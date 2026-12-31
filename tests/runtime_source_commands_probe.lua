local root = vim.fn.tempname()
vim.fn.mkdir(root)
local reports = {}
local function outcome(f)
  local ok, err = pcall(f)
  return ok and 'ok' or (tostring(err):match('E%d+') or tostring(err))
end
local function run(command)
  return outcome(function() vim.cmd(command) end)
end
for _, cmd in ipairs({'finish', 'scriptencoding utf-8', 'source!', 'source ' .. root .. '/missing',
                        '1source ' .. root .. '/missing'}) do
  reports[#reports+1] = run(cmd)
end
local path = root .. '/source with space.vim'
vim.fn.writefile({'scriptencoding utf-8', 'let g:from_file = "한글"',
  'try', 'try', 'finish', 'finally', 'let g:from_file .= "1"', 'endtry',
  'finally', 'let g:from_file .= "2"', 'endtry', 'let g:from_file .= "X"'}, path)
reports[#reports+1] = run('source ' .. vim.fn.fnameescape(path))
assert(vim.g.from_file == '한글12', vim.inspect(vim.g.from_file))
reports[#reports+1] = vim.g.from_file
for _, named in ipairs({false, true}) do
  vim.cmd.enew({bang=true})
  if named then vim.api.nvim_buf_set_name(0,root .. '/buffer-source.vim') end
  vim.api.nvim_buf_set_lines(0,0,-1,true,{'let g:from_buf = "first"', 'let g:from_buf = "selected"',
                                         'let g:from_buf .= expand("<slnum>")', 'let g:from_buf .= "last"'})
  reports[#reports+1] = run('2,3source')
  reports[#reports+1] = vim.g.from_buf
  assert(vim.g.from_buf:match('^selected%d+$'))
  vim.api.nvim_buf_set_lines(0,0,-1,true,{'error("unexpected first")','vim.g.from_lua = 37','error("unexpected last")'})
  reports[#reports+1] = run('2lua')
  assert(vim.g.from_lua == 37, "buffer Lua range was skipped")
  reports[#reports+1] = vim.g.from_lua
end
vim.cmd.enew({bang=true})
local keys=root .. '/normal'
vim.fn.writefile({'iHello' .. string.char(27)},keys,'b')
reports[#reports+1] = run('source! '..vim.fn.fnameescape(keys)..' | let g:after_keys = 1')
reports[#reports+1] = {vim.api.nvim_get_current_line(),vim.g.after_keys}
for _, mod in ipairs({'tab','vertical','topleft'}) do
  reports[#reports+1] = run(mod..' options')
  reports[#reports+1] = vim.env.OPTWIN_CMD
  vim.cmd('silent! only!')
end
vim.fn.delete(root,'rf')
vim.fn.writefile({vim.json.encode(reports)},assert(vim.env.REOVIM_REPORT))
