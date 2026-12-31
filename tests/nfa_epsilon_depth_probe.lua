-- Logical expansion-limit boundary and recovery through public production APIs.
vim.o.regexpengine=2
local records={}
for _,limit in ipairs({8,1000})do
 vim.o.maxmempattern=limit
 for _,n in ipairs({0,512,1600,1665,1666,1667,1700,2000,2500})do
  local pattern=string.rep([[\%(\)]],n)..[[\([ab]\)\?c]]
  for _,text in ipairs({'abc','ac','x'})do
   vim.v.errmsg='';local ok,result=pcall(function()return {vim.fn.matchstrpos(text,pattern),vim.fn.matchlist(text,pattern),vim.fn.substitute(text,pattern,'X','g')}end)
   local error=vim.v.errmsg
   local recovery=vim.fn.matchlist('aaa',[[\(a\|b\)\+]])
   records[#records+1]={limit,n,text,ok,result,error,recovery}
  end
 end
end
vim.fn.writefile({vim.json.encode(records)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
