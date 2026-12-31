local rows={};local base=vim.api.nvim_get_current_buf();local other=vim.api.nvim_create_buf(true,false)
vim.api.nvim_buf_set_lines(base,0,-1,false,{'one','two','three','four','five','six','seven','eight','nine','ten'})
vim.api.nvim_buf_set_lines(other,0,-1,false,{'one','two','three','four','five','six','seven','eight','nine','ten'})
vim.api.nvim_buf_set_name(base,'demo.c');vim.api.nvim_buf_set_name(other,'other.c')
for _,loc in ipairs({false,true})do
 local set=loc and function(items)return vim.fn.setloclist(0,items,'r')end or function(items)return vim.fn.setqflist(items,'r')end
 local get=loc and function()return vim.fn.getloclist(0,{items=1,idx=1,size=1})end or function()return vim.fn.getqflist({items=1,idx=1,size=1})end
 for variant=1,4 do
  local items=variant==1 and {} or {{bufnr=base,lnum=2,col=1,text='first',valid=variant~=2 and 1 or 0},{bufnr=base,lnum=2,col=3,text='same line',valid=1},{bufnr=base,lnum=5,col=2,text='last',valid=1},{bufnr=other,lnum=2,col=1,text='other first',valid=1},{bufnr=other,lnum=5,col=1,text='other last',valid=1}}
  for _,command in ipairs({'above','below','before','after'})do
   for _,line in ipairs({1,2,3,5,7})do
    for _,column in ipairs({0,2,5})do
     for _,count in ipairs({1,2,4})do
      vim.api.nvim_set_current_buf(variant==4 and other or base);assert(set(items)==0);vim.api.nvim_win_set_cursor(0,{line,column});vim.v.errmsg=''
      local cmd=count..(loc and 'l' or 'c')..command;local ok,e=pcall(vim.cmd,cmd)
      rows[#rows+1]={loc,variant,cmd,line,column,ok,ok and ''or tostring(e),vim.v.errmsg,vim.api.nvim_get_current_buf(),vim.api.nvim_win_get_cursor(0),get()}
     end
    end
   end
  end
  for _,suffix in ipairs({'do','fdo'})do
   vim.api.nvim_set_current_buf(base);assert(set(items)==0);vim.g.qf_visits={};vim.v.errmsg=''
   local cmd=(loc and 'l'or'c')..suffix..' call add(g:qf_visits,[bufnr(),line("."),col(".")])';local ok,e=pcall(vim.cmd,cmd)
   rows[#rows+1]={loc,variant,suffix,ok,ok and ''or tostring(e),vim.v.errmsg,vim.g.qf_visits,get()}
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
