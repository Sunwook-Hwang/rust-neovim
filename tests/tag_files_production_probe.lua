local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.o.tags=root..'/tags'
vim.o.tagfunc=''
vim.o.taglength=0
local rows={}
for _,name in ipairs({'a.c','b.c','目录.c','untitled.c'})do
 vim.cmd('edit '..vim.fn.fnameescape(root..'/'..name))
 for _,help in ipairs({false,true})do
  vim.bo.buftype=help and 'help' or ''
  for _,relative in ipairs({false,true})do
   vim.o.tagrelative=relative
   for _,pattern in ipairs({'alpha','^a','^目录','^missing'})do
    local result=vim.fn.taglist(pattern)
    rows[#rows+1]={name,help,relative,pattern,result}
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
