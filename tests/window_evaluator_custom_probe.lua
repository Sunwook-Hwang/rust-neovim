-- Production position/tab-variable/directory/buffer contracts for direct window owners.
local rows={}
local function record(label,fn)
 local ok,value=pcall(fn)
 rows[#rows+1]={label,ok,ok and value or tostring(value)}
end
vim.api.nvim_buf_set_lines(0,0,-1,true,{'first','  한🙂é','last'})
vim.cmd('tabnew');vim.api.nvim_buf_set_lines(0,0,-1,true,{'other','tab'})
vim.cmd('tabfirst');vim.cmd('vsplit')
for _,tab in ipairs({0,1,2,3,-1,2147483647}) do
 for _,name in ipairs({'rvi_owner','&tabstop','&','missing'}) do
  record('gettabvar '..tab..' '..name,function()
   return {vim.fn.gettabvar(tab,name,'fallback'),vim.fn.tabpagenr(),vim.fn.win_getid()}
  end)
 end
 record('settabvar '..tab,function()
  vim.fn.settabvar(tab,'rvi_owner',{tab,17})
  return {vim.fn.gettabvar(tab,'rvi_owner'),vim.fn.tabpagenr(),vim.fn.win_getid()}
 end)
 for _,window in ipairs({0,1,2,3,-1}) do
  record('getcwd '..window..' '..tab,function()return vim.fn.getcwd(window,tab)end)
  record('haslocaldir '..window..' '..tab,function()return vim.fn.haslocaldir(window,tab)end)
 end
end
for _,position in ipairs({'.','v','w0','w$','$',"'x",'invalid',{1,1},{2,3},{3,'$'},{0,1},{99,1}}) do
 for _,name in ipairs({'line','col','charcol'}) do
  record(name..' '..vim.inspect(position),function()return vim.fn[name](position)end)
 end
end
for _,virtual in ipairs({'','all','onemore','block'}) do
 vim.o.virtualedit=virtual
 for _,position in ipairs({{1,1},{2,3},{3,99}}) do
  record('cursor '..virtual..' '..vim.inspect(position),function()
   local result=vim.fn.cursor(position)
   return {result,vim.fn.getcurpos(),vim.fn.winsaveview()}
  end)
 end
end
for _,line in ipairs({0,1,2,3,4,99}) do
 record('append/delete '..line,function()
  local buffer=vim.api.nvim_create_buf(false,true)
  vim.api.nvim_buf_set_lines(buffer,0,-1,true,{'a','b','c'})
  local append=vim.fn.appendbufline(buffer,line,{'x','한🙂'})
  local delete=vim.fn.deletebufline(buffer,line,line+1)
  local result={append,delete,vim.api.nvim_buf_get_lines(buffer,0,-1,true),vim.fn.getcurpos()}
  vim.api.nvim_buf_delete(buffer,{force=true})
  return result
 end)
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT)
