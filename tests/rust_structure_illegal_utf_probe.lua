local records={}
local samples={'','ASCII only','한글 é 😀','\192\128','\195\131','\237\160\128','\248\136\128\128\128','\253\191\191\191\191\191','\226\130','\255','A\128B','\194X','áb','\239\187\191'}
local tails={1,32,127,128,131,191,192,255}
for lead=128,255 do
 for _,tail in ipairs(tails) do samples[#samples+1]=string.char(lead,tail,128,128,128,128)..'Z' end
end
local seed=177
for i=1,128 do
 local bytes={}
 for j=1,64 do seed=(seed*1664525+1013904223)%4294967296;local b=math.floor(seed/16777216);if b==0 or b==10 then b=32 end;bytes[j]=string.char(b) end
 samples[#samples+1]=table.concat(bytes)
end
vim.o.belloff='all'
vim.o.virtualedit='all'
for _,encoding in ipairs({'','utf-8','latin1','iso-8859-15'}) do
 vim.bo.fileencoding=encoding
 for id,s in ipairs(samples) do
  vim.api.nvim_buf_set_lines(0,0,-1,false,{'prefix',s,'tail'})
  for _,col in ipairs({0,math.floor(#s/2),#s}) do
   vim.fn.setpos('.',{0,2,col+1,1})
   local initial=vim.fn.getcurpos()
   vim.v.errmsg=''
   local ok,err=pcall(vim.cmd,'normal! 8g8')
   records[#records+1]={encoding,id,col,initial,vim.fn.getcurpos(),ok,ok and '' or tostring(err),vim.v.errmsg,vim.bo.fileencoding}
  end
 end
end
vim.fn.writefile({vim.json.encode(records)},assert(os.getenv('REOVIM_REPORT')))
vim.cmd('qa!')
