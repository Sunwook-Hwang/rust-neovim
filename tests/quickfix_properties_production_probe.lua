local rows={}
vim.cmd([[function! QfPropertyFixture(info)
 return []
endfunction]])
local requests={{},{all=1},{items=1,context=1,quickfixtextfunc=1},{all=1,nr=0},{all=1,nr=1},{all=1,nr='$'},{all=1,nr=-1},{all=1,nr='bad'},{all=1,id=-1},{all=1,idx=-1},{all=1,idx=2},{all=1,idx='bad'},{all=1,nr=4294967297},{all=1,id=4294967296}}
local function record(label,loc)
 for _,what in ipairs(requests)do
  vim.v.errmsg=''
  local ok,result=pcall(loc and vim.fn.getloclist or vim.fn.getqflist,unpack(loc and {0,what} or {what}))
  if ok and type(result.quickfixtextfunc)=='function' then
   local callable,result_value=pcall(result.quickfixtextfunc,{})
   result.quickfixtextfunc={kind='function',ok=callable,result=result_value}
  end
  rows[#rows+1]={label,what,ok,ok and result or tostring(result),vim.v.errmsg}
 end
end
for _,loc in ipairs({false,true})do
 local set=loc and function(action,what)return vim.fn.setloclist(0,{},action,what)end or function(action,what)return vim.fn.setqflist({},action,what)end
 record('empty',loc)
 for i=1,3 do
  assert(set(' ',{items={{bufnr=vim.api.nvim_get_current_buf(),lnum=i,text='组合',user_data={i,{nested=true}}},{text='invalid',valid=0}},title='properties '..i,context={i,{nested=true}},quickfixtextfunc='QfPropertyFixture'})==0)
 end
 record('history',loc)
 vim.cmd(loc and 'lopen' or 'copen');record('opened',loc)
 vim.cmd('split');record('split reference',loc);vim.cmd('close')
 vim.cmd(loc and 'lclose' or 'cclose')
 for _,cb in ipairs({vim.fn['function']('QfPropertyFixture'),vim.fn['function']('QfPropertyFixture',{}),function()return {}end})do
  assert(set('r',{quickfixtextfunc=cb})==0)
  record('callback',loc)
 end
 assert(set('f',vim.empty_dict())==0);record('freed',loc)
end
for _,what in ipairs({{lines={}},{lines={'demo.c:1:message','invalid'},efm='%f:%l:%m'},{lines={'text'},efm='%q'},{lines={'text'},efm=7},{lines='bad'}})do
 vim.v.errmsg='';local ok,result=pcall(vim.fn.getqflist,what);rows[#rows+1]={'lines',ok,ok and result or tostring(result),vim.v.errmsg}
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
