local rows={};vim.o.efm='%f:%l:%m'
vim.cmd([[function! QfSetterFixture(info)
 return []
endfunction]])
local function normalize(result)
 if type(result)=='table' and type(result.quickfixtextfunc)=='function'then local ok,v=pcall(result.quickfixtextfunc,{});result.quickfixtextfunc={kind='function',ok=ok,result=v}end
 return result
end
local requests={{},{title='new'},{title=7,context='last'},{items={}},{items={7,'bad',vim.NIL,{bufnr=1,lnum=1,text='first',valid=0},{bufnr=1,lnum=4,text='last',user_data={nested={1,2}}}}},{items={{bufnr=999999,lnum=2},{bufnr=999998,lnum=3,valid=1},{bufnr=1,lnum=2,text=7,pattern='pat',module='组合',type='W',vcol=-1}}},{items='bad',idx=1},{lines={'demo.c:2:text','invalid'},efm='%f:%l:%m'},{lines={'text'},efm='%q'},{lines={'text'},efm=7},{lines='bad'},{context={nested={1,2}}},{idx=0},{idx=2},{idx='$'},{idx='bad'},{idx={}},{quickfixtextfunc='QfSetterFixture'},{quickfixtextfunc=7},{quickfixtextfunc={}},{nr=4,title='next'},{nr=-1,title='bad'},{nr=0,title='current'},{nr='$',context=7},{nr='bad'},{nr=4294967297,title='narrow'},{id=-1,title='bad'},{id=0,title='bad'}}
for _,loc in ipairs({false,true})do
 local set=loc and function(a,w)return vim.fn.setloclist(0,{},a,w)end or function(a,w)return vim.fn.setqflist({},a,w)end
 local get=loc and function()return normalize(vim.fn.getloclist(0,{all=1}))end or function()return normalize(vim.fn.getqflist({all=1}))end
 for _,shown in ipairs({false,true})do
  for _,action in ipairs({' ','a','r','u'})do
   for _,what in ipairs(requests)do
    assert(set('f',vim.empty_dict())==0)
    for index=1,3 do assert(set(' ',{items={{bufnr=1,lnum=1,col=2,text='base'},{bufnr=1,lnum=3,col=4,text='near'},{bufnr=1,lnum=7,text='far'}},idx=2,title='base '..index,context={base=index},quickfixtextfunc='QfSetterFixture'})==0)end
    if shown then vim.cmd(loc and 'lopen' or 'copen')end
    vim.v.errmsg='';local ok,result=pcall(set,action,next(what)and what or vim.empty_dict());local error=vim.v.errmsg
    rows[#rows+1]={loc,shown,action,what,ok,ok and result or tostring(result),error,get()}
    if shown then vim.cmd(loc and 'lclose' or 'cclose')end
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
