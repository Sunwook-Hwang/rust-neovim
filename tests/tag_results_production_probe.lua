local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.cmd('edit '..vim.fn.fnameescape(root..'/nested/deep/buf.c'))
vim.o.tags=root..'/tags';vim.o.tagfunc='';local rows={}
local function capture(f)local ok,value=pcall(f);rows[#rows+1]={ok,value}end
for _,help in ipairs({false,true})do vim.bo.buftype=help and 'help' or ''
 for _,case in ipairs({'followic','ignore','match'})do vim.o.tagcase=case
  for _,pattern in ipairs({'','a','alpha','beta','目录','missing','[','/^alpha'})do
   capture(function()return vim.fn.getcompletion(pattern,'tag')end)
   capture(function()return vim.fn.taglist(pattern)end)
  end
 end
end
vim.bo.buftype=''
vim.cmd([[function! TagResultCallback(name, flags, info)
 return [{'name': a:name, 'filename': 'a.c', 'cmd': '1', 'kind': 'f'}]
endfunction]])
for _,mode in ipairs({'set','setglobal','setlocal'})do
 for _,cb in ipairs({'TagResultCallback','{name, flags, info -> v:null}',''})do
  vim.cmd('set tagfunc=');capture(function()vim.cmd(mode..' tagfunc='..vim.fn.escape(cb,[[ \]]));return {vim.o.tagfunc,vim.bo.tagfunc,vim.fn.taglist('alpha')}end)
  vim.cmd('new');capture(function()return {vim.o.tagfunc,vim.bo.tagfunc,vim.fn.taglist('alpha')}end);vim.cmd('bwipe!')
  capture(function()vim.cmd('setlocal tagfunc=[')end);capture(function()vim.fn.garbagecollect();return vim.fn.taglist('beta')end)
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
