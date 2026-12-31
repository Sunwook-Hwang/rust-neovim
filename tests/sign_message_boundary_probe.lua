-- Selected sign listing/error function contracts through real Ex/builtin callers.
local records={};local function record(name,run)
  vim.v.errmsg='';local ok,value=pcall(run);records[#records+1]={name,ok,value,vim.v.errmsg}
end
local buffer=vim.api.nvim_get_current_buf()
vim.api.nvim_buf_set_lines(buffer,0,-1,false,{'first','한글 é 界','last'})
vim.api.nvim_buf_set_name(buffer,'/tmp/reovim-sign-message.txt')
vim.fn.sign_define('BoundarySign',{text='界',texthl='ErrorMsg',linehl='Search',numhl='CursorLine'})
local longname='N'..string.rep('x',600);local longgroup='G'..string.rep('y',600)
vim.fn.sign_define(longname,{text='🙂',priority=-2147483648})
vim.fn.sign_define('BoundaryIcon',{icon='/tmp/reovim-icon-missing',text='A'})
vim.fn.sign_place(1,'BoundaryGroup','BoundarySign',buffer,{lnum=1,priority=2147483647})
vim.fn.sign_place(2,longgroup,longname,buffer,{lnum=2,priority=10})
for _,command in ipairs({'sign list','sign list BoundarySign','sign list '..longname,'sign list BoundaryIcon','sign place buffer='..buffer,'sign place group=* buffer='..buffer,'sign place group='..longgroup..' buffer='..buffer,'sign nonsense','sign define','sign list UnknownBoundary','sign place','sign jump 0','sign jump -1','sign jump 2147483647 buffer='..buffer,'sign define MissingText text=abcd','sign define BoundarySign nonsense','sign unplace bogus','sign jump 1 file=/tmp/no-buffer-reovim'}) do
 record(command,function()return vim.api.nvim_exec2(command,{output=true})end)
end
for _,text in ipairs({'abc','\n','\t','é🙂界'}) do
 record('invalid text '..text,function()return vim.fn.sign_define('BoundaryBad',{text=text})end)
end
io.stdout:write(vim.json.encode(records));vim.cmd('qa!')
