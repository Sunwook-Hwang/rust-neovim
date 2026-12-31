local rows={};local base=vim.api.nvim_get_current_buf();vim.api.nvim_buf_set_name(base,'demo.c');vim.api.nvim_buf_set_lines(base,0,-1,false,{'one','two','three','four'})
local function result_text(v)return tostring(v):gsub("0x[%da-fA-F]+","<address>")end
local calls={};local mode='default';local nested=false;local location=false;local parent=vim.api.nvim_get_current_win()
_G.QfRenderActual=function(info)
 calls[#calls+1]=vim.deepcopy(info)
 if mode=='list' then return {'custom one','', 'UTF组合 é'} end
 if mode=='short' then return {'first only'} end
 if mode=='number' then return 123 end
 if mode=='mixed' then return {'first',17,{'invalid'},'ignored'} end
 if mode=='invalid-first' then return {{'invalid'},'ignored'} end
 if mode=='error' then error('render callback fixture error') end
 if mode=='lock' then
  local ok,err=pcall(vim.api.nvim_buf_set_lines,base,0,1,false,{'should be locked'})
  assert(not ok and tostring(err):find("E565",1,true));calls[#calls+1]={locked=not ok,error=tostring(err)}
  return {'locked custom'}
 end
 if mode=='reentry' and not nested then
  nested=true
  local ok,ret=pcall(function()
   local what={items={{bufnr=base,lnum=4,col=2,text='nested append'}}}
   if location then return vim.fn.setloclist(parent,{},'a',what) else return vim.fn.setqflist({},'a',what)end
  end)
  assert(ok and ret==0);calls[#calls+1]={nested=ok,result=result_text(ret)}
 end
 return {}
end
_G.QfRenderGlobal=function(info)calls[#calls+1]={global=vim.deepcopy(info)};return {'global custom'}end
local function set(action,what)
 if location then return vim.fn.setloclist(parent,{},action,what)else return vim.fn.setqflist({},action,what)end
end
local function snapshot(label,status,ret)
 assert(vim.bo.filetype=="qf" and not vim.bo.modifiable)
 local q=location and vim.fn.getloclist(parent,{items=1,id=0,size=1,title=1})or vim.fn.getqflist({items=1,id=0,size=1,title=1})
 rows[#rows+1]={label,status,result_text(ret),vim.api.nvim_buf_get_lines(0,0,-1,false),q,vim.deepcopy(calls),vim.bo.filetype,vim.bo.modifiable,vim.bo.modified,vim.api.nvim_buf_get_lines(base,0,-1,false)}
end
for _,loc in ipairs({false,true})do
 location=loc
 for _,which in ipairs({'default','list','short','number','mixed','invalid-first','error','lock','reentry'})do
  mode=which;calls={};nested=false;vim.api.nvim_set_current_win(parent);vim.api.nvim_set_current_buf(base)
  local entries={{bufnr=base,lnum=2,end_lnum=4,col=1,end_col=5,type='W',nr=123,text='  text\n\t next'}, {module='module',lnum=1,col=3,type='I',nr=1,text='UTF组合 é'}, {pattern='^  pattern\n  tail',text='  pattern text'}, {text='   ^^^^\n\t next'}, {lnum=3,type='N',nr=2147483647,text='note'}, {lnum=4,type='E',nr=9,text='error'}}
  vim.o.quickfixtextfunc=which=='default'and''or'v:lua.QfRenderActual'
  local initialok,initialret=pcall(set,' ',{items=entries,title='render '..which});rows[#rows+1]={which..' set',initialok,result_text(initialret)}
  local ok,ret=pcall(vim.cmd,loc and'lopen'or'copen');snapshot(which..' open',ok,ret)
  calls={};nested=false;local success,result=pcall(set,'a',{items={{filename='alias.c',lnum=1,text='append'}, {text='  continuation'}}});snapshot(which..' append',success,result)
  vim.cmd(loc and'lclose'or'cclose');vim.api.nvim_set_current_win(parent)
  vim.o.quickfixtextfunc='v:lua.QfRenderGlobal';calls={};nested=false
  local localcb=which=='default'and''or'v:lua.QfRenderActual'
  local success2,result2=pcall(set,'r',{items=entries,quickfixtextfunc=localcb});local openok,openret=pcall(vim.cmd,loc and'lopen'or'copen');snapshot(which..' local precedence',success2,result2);rows[#rows+1]={which..' local open',openok,result_text(openret)}
  vim.cmd(loc and'lclose'or'cclose');vim.api.nvim_set_current_win(parent);vim.o.quickfixtextfunc=''
  set('f',vim.empty_dict())
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
