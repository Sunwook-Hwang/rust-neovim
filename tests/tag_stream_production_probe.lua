local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.o.tagrelative=false
vim.o.tagfunc=''
vim.o.taglength=0
local rows={}
for _,encoding in ipairs({'utf-8','latin1'})do for _,sorted in ipairs({0,1,2})do
 vim.o.tags=root..'/tags-'..encoding..'-'..sorted
 for _,ignorecase in ipairs({false,true})do
  vim.o.ignorecase=ignorecase
  for _,tagbsearch in ipairs({false,true})do
   vim.o.tagbsearch=tagbsearch
   for _,pattern in ipairs({'name000','name050','name099','name100','name199','NAME050','éclair','^name00','^name19','^é','^missing','name999'})do
    local ok,result=pcall(vim.fn.taglist,pattern);assert(ok,vim.inspect({encoding,sorted,ignorecase,tagbsearch,pattern,result,vim.fn.execute('messages')}))
    rows[#rows+1]={encoding,sorted,ignorecase,tagbsearch,pattern,result}
   end
  end
 end
end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
