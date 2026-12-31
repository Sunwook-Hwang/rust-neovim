local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.o.tags=root..'/tags'
vim.o.tagrelative=false
vim.o.tagfunc=''
local rows={}
for _,magic in ipairs({false,true})do
 vim.o.magic=magic
 for _,limit in ipairs({0,1,4,32})do
  vim.o.taglength=limit
  for _,pattern in ipairs({'','alpha','^alpha','^a','^目录','beta','^b','^z','\\<alpha','^missing'})do
   local ok,result=pcall(vim.fn.taglist,pattern)
   assert(ok,vim.inspect({magic,limit,pattern,result}))
   rows[#rows+1]={magic,limit,pattern,result}
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
