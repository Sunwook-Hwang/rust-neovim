local api, fn, rows = vim.api, vim.fn, {}
local function command(cmd)
  local ok, err = pcall(vim.cmd,cmd)
  rows[#rows+1] = {cmd,ok,tostring(err):match('E%d+') or '',fn.getline(1,'$'),fn.line('.')}
end
command('diffget')
local original = api.nvim_get_current_buf()
vim.cmd.file('leftprobe')
api.nvim_buf_set_lines(original,0,-1,false,{'one','left','same','tail'})
vim.cmd.diffthis()
command('diffget')
vim.cmd.vnew()
local right = api.nvim_get_current_buf()
vim.cmd.file('rightprobe')
api.nvim_buf_set_lines(right,0,-1,false,{'one','right','same','tail','more'})
command('diffget rightprobe')
vim.cmd.diffthis()
vim.cmd.diffupdate()
for _,arg in ipairs({'1000000000','notfound','leftprobe','rightprobe','000'..original,'  '}) do
  command('2diffget ' .. arg)
end
api.nvim_buf_set_lines(original,1,2,false,{'changed'})
vim.cmd.diffupdate()
api.nvim_win_set_cursor(0,{2,0})
command('normal! '..original..'do')
api.nvim_buf_set_lines(right,1,2,false,{'put'})
vim.cmd.diffupdate()
command('normal! '..original..'dp')
rows[#rows+1] = {'target',api.nvim_buf_get_lines(original,0,-1,false)}
vim.bo[original].modifiable=false
command('diffput')
vim.bo[original].modifiable=true
vim.cmd.vnew()
vim.cmd.file('thirdprobe')
vim.cmd.diffthis()
command('diffget')
vim.cmd.diffoff()
command('diffget')
vim.cmd('diffoff!')
vim.bo.buftype='prompt'
command('normal! do')
command('normal! dp')
fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
