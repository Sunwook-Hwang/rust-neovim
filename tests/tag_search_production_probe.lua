
local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.cmd('edit '..vim.fn.fnameescape(root..'/a.c'))
vim.o.tags=root..'/tags';vim.o.runtimepath=root..'/runtime1,'..root..'/runtime2';vim.o.helpfile=root..'/fallback/help.txt'
local mode=0
_G.TagSearchContract=function(pattern,flags,info)
 if mode==0 then return vim.NIL end
 if mode==1 then return {} end
 if mode==2 then return {{name='callback',filename=root..'/a.c',cmd='1',kind='f',user_data='payload'}}end
 if mode==3 then return 'invalid' end
 if mode==4 then error('contract callback failure')end
 vim.o.ignorecase=not vim.o.ignorecase;vim.api.nvim_win_set_cursor(0,{2,0})
 return vim.NIL
end
local rows={}
local function stable(result)
 if type(result)=='string' then return result:gsub('0x%x+','<address>')end
 return result
end
for _,tc in ipairs({'followic','ignore','match','followscs','smart'})do
 vim.o.tagcase=tc
 for _,localcase in ipairs({'','match'})do
  vim.bo.tagcase=localcase
  for _,ic in ipairs({false,true})do for _,scs in ipairs({false,true})do for _,binary in ipairs({false,true})do
   vim.o.ignorecase=ic;vim.o.smartcase=scs;vim.o.tagbsearch=binary
   for _,length in ipairs({0,3})do
    vim.o.taglength=length
    for _,help in ipairs({false,true})do
     vim.bo.buftype=help and 'help' or ''
     for _,pattern in ipairs({'alpha','ALPHA','^a','[','目录','alpha@de','missing'})do
      vim.o.tagfunc=''
      local ok,result=pcall(vim.fn.taglist,pattern)
      rows[#rows+1]={tc,localcase,ic,scs,binary,length,help,pattern,ok,stable(result),vim.o.ignorecase,vim.bo.buftype}
     end
    end
   end
  end end end
 end
end
vim.bo.buftype='';vim.o.taglength=0
for m=0,5 do mode=m
 for _,ic in ipairs({false,true})do for _,pattern in ipairs({'alpha','^a','missing'})do
  vim.o.ignorecase=ic;vim.o.tagfunc='v:lua.TagSearchContract';vim.api.nvim_win_set_cursor(0,{1,0})
  local ok,result=pcall(vim.fn.taglist,pattern)
  rows[#rows+1]={m,ic,pattern,ok,stable(result),vim.o.ignorecase,vim.bo.buftype,vim.api.nvim_win_get_cursor(0)}
 end end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
