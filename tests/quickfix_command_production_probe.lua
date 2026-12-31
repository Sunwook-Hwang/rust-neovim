local rows={};local base=vim.api.nvim_get_current_buf();vim.api.nvim_buf_set_name(base,'demo.c');vim.api.nvim_buf_set_lines(base,0,-1,false,{'one','two','three','four','five'})
local parent=vim.api.nvim_get_current_win();local location=false
local function text(v)return tostring(v):gsub('0x[%da-fA-F]+','<address>')end
local function get(what)
 if location then if what==nil then return vim.fn.getloclist(parent)else return vim.fn.getloclist(parent,what)end end
 if what==nil then return vim.fn.getqflist()else return vim.fn.getqflist(what)end
end
local function set(items,action,what)
 if location then
  if action==nil then return vim.fn.setloclist(parent,items)elseif what==nil then return vim.fn.setloclist(parent,items,action)else return vim.fn.setloclist(parent,items,action,what)end
 end
 if action==nil then return vim.fn.setqflist(items)elseif what==nil then return vim.fn.setqflist(items,action)else return vim.fn.setqflist(items,action,what)end
end
local function call(label,fn)
 local ok,ret=pcall(fn);rows[#rows+1]={label,ok,ok and ret or text(ret)}
 return ok,ret
end
local entries={{bufnr=base,lnum=1,text='first'},{text='invalid'},{bufnr=base,lnum=2,text='same file'},{filename='other.c',lnum=1,text='other'},{bufnr=base,lnum=3,text='back to first'}}
for _,loc in ipairs({false,true})do
 location=loc;vim.api.nvim_set_current_win(parent);vim.api.nvim_set_current_buf(base)
 for _,args in ipairs({{}, {vim.empty_dict()}, {123}, {'invalid'}, {false}, {vim.NIL}, {{},''}, {{},'aa'}, {{},'r',123}, {{},'r',{1,2}}, {{},'r',vim.NIL}, {{},true}, {{},' '}, {{},'a','title string'}, {{},'r',{items=entries,title='valid',context={nested={1,2}}}}, {{},'u',{items=entries,idx=3}}, {{},'r',vim.empty_dict()}, {entries}})do
  call('set '..vim.inspect(args),function()return set(unpack(args))end)
  call('get default after set',function()return get()end)
  for _,what in ipairs({vim.empty_dict(),{all=1},{items=1,idx=1,size=1,title=1,context=1,id=0},{nr=999,items=1},{id=4294967295,title=1},123,'invalid',{1,2},vim.NIL})do call('get '..vim.inspect(what),function()return get(what)end)end
 end
 assert(set({},' ',{items=entries,title='window',idx=3})==0)
 vim.cmd(loc and'lwindow'or'cwindow');local qbuf=vim.api.nvim_get_current_buf()
 rows[#rows+1]={'opened window',vim.api.nvim_buf_get_lines(qbuf,0,-1,false),vim.api.nvim_win_get_cursor(0),vim.fn.getwinvar(0,'quickfix_title')}
 if loc then
  call('get reference window',function()return vim.fn.getloclist(0,{all=1})end)
  call('set reference window',function()return vim.fn.setloclist(0,{},'a',{title='reference title'})end)
 end
 vim.cmd(loc and'lbottom'or'cbottom');rows[#rows+1]={'bottom',vim.api.nvim_win_get_cursor(0)}
 vim.cmd(loc and'lclose'or'cclose');vim.api.nvim_set_current_win(parent)
 assert(set({},'r',{items={{text='invalid'}},title='no valid'})==0);vim.cmd(loc and'lwindow'or'cwindow');rows[#rows+1]={'invalid stays closed',#vim.api.nvim_list_wins()}
 assert(set({},'r',{items=entries,idx=1})==0)
 for _,command in ipairs(loc and{'ldo','lfdo'}or{'cdo','cfdo'})do
  vim.g.qf_iteration={};call(command,function()vim.cmd(command..' call add(g:qf_iteration,[bufnr(),line(".")])');return vim.g.qf_iteration end)
  rows[#rows+1]={'index after '..command,get({idx=1,size=1})}
 end
 vim.api.nvim_set_current_win(parent);vim.api.nvim_set_current_buf(base)
 call('file initialize',function()vim.cmd((loc and'lgetfile'or'cgetfile')..' errors.txt');return get({items=1,title=1,size=1})end)
 call('file append',function()vim.cmd((loc and'laddfile'or'caddfile')..' errors.txt');return get({items=1,title=1,size=1})end)
 set({},'f',vim.empty_dict())
 if loc then call('missing location window',function()vim.cmd('lwindow');return 0 end)end
end
for _,value in ipairs({0,999999,-1,'invalid',vim.empty_dict()})do
 call('invalid location get '..vim.inspect(value),function()return vim.fn.getloclist(value,{all=1})end)
 call('invalid location set '..vim.inspect(value),function()return vim.fn.setloclist(value,{},'r',{items=entries})end)
end
for _,value in ipairs({'','function(doesnotexist)','v:lua.QfMissing','not valid('})do
 call('quickfixtextfunc '..value,function()vim.o.quickfixtextfunc=value;return vim.o.quickfixtextfunc end)
end
vim.o.quickfixtextfunc=''
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
