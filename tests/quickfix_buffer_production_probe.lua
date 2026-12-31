local rows={};local base=vim.api.nvim_get_current_buf();vim.api.nvim_buf_set_name(base,'demo.c');vim.api.nvim_buf_set_lines(base,0,-1,false,{'one','two','three','four','five'})
local parent=vim.api.nvim_get_current_win();local location=false;local phase='plain';local busy=false;local events={};local lines={};local ns=vim.api.nvim_create_namespace('quickfix-buffer-fixture');local qbuf
local function set(action,what)
 if location then return vim.fn.setloclist(parent,{},action,what)else return vim.fn.setqflist({},action,what)end
end
local function clean(v)return tostring(v):gsub('0x[%da-fA-F]+','<address>')end
local function record(label)
 local q=location and vim.fn.getloclist(parent,{items=1,size=1,title=1,id=0,idx=1,qfbufnr=1,winid=1})or vim.fn.getqflist({items=1,size=1,title=1,id=0,idx=1,qfbufnr=1,winid=1})
 local b=q.qfbufnr;assert(b~=0 and vim.api.nvim_buf_is_valid(b));qbuf=b
 local wins={};for _,w in ipairs(vim.api.nvim_list_wins())do if vim.api.nvim_win_get_buf(w)==b then
  wins[#wins+1]={w,vim.api.nvim_win_get_cursor(w),vim.fn.getwinvar(w,'quickfix_title'),vim.api.nvim_win_get_option(w,'smoothscroll')}
 end end
 rows[#rows+1]={label,q,vim.api.nvim_buf_get_lines(b,0,-1,false),vim.api.nvim_buf_get_extmarks(b,ns,0,-1,{details=true}),wins,vim.deepcopy(events),vim.deepcopy(lines),vim.api.nvim_get_current_win(),vim.api.nvim_get_current_buf(),vim.api.nvim_get_option_value('modifiable',{buf=b}),vim.api.nvim_get_option_value('modified',{buf=b}),vim.api.nvim_get_option_value('filetype',{buf=b})}
end
local group=vim.api.nvim_create_augroup('QuickfixBufferContract',{clear=true})
for _,name in ipairs({'FileType','BufReadPost','BufWinEnter'})do
 vim.api.nvim_create_autocmd(name,{group=group,pattern=name=='FileType'and'qf'or'quickfix',callback=function(info)
  events[#events+1]={name,info.buf,vim.api.nvim_get_current_buf(),vim.api.nvim_get_current_win(),vim.api.nvim_get_option_value('modifiable',{buf=info.buf})}
  if busy then return end
  busy=true
  if phase=='nested'and name=='BufReadPost'then local ok,ret=pcall(set,'a',{items={{bufnr=base,lnum=4,text='autocmd append'}}});events[#events+1]={nested=ok,result=clean(ret)}
  elseif phase=='title'and name=='FileType'then local ok,ret=pcall(set,'a',{title='autocmd title'});events[#events+1]={title=ok,result=clean(ret)}
  elseif phase=='gc'then vim.cmd('call garbagecollect()');events[#events+1]={'gc'}
  elseif phase=='window'and name=='BufWinEnter'then vim.wo.cursorline=true;vim.wo.scrolloff=1
  end
  busy=false
 end})
end
for _,loc in ipairs({false,true})do
 location=loc
 for _,p in ipairs({'plain','events','nested','title','gc','window'})do
  phase=p;busy=false;events={};lines={};vim.api.nvim_set_current_win(parent);vim.api.nvim_set_current_buf(base)
  local entries={{bufnr=base,lnum=2,text='first'},{bufnr=base,lnum=4,text='last'},{text='   ^^^^'}}
  assert(set(' ',{items=entries,title='buffer '..p})==0);vim.cmd(loc and'lopen'or'copen');record(p..' open')
  local observing=true;assert(vim.api.nvim_buf_attach(qbuf,false,{on_lines=function(_,b,tick,first,last,new,bytes)if not observing then return true end;lines[#lines+1]={b,tick,first,last,new,bytes}end}))
  vim.api.nvim_buf_set_extmark(qbuf,ns,0,1,{end_row=1,end_col=1,right_gravity=false,end_right_gravity=true})
  events={};lines={};assert(set('a',{items={{bufnr=base,lnum=3,col=2,text='append UTF组合'},{text='tail'}},title='append title'})==0);record(p..' append')
  events={};lines={};assert(set('r',{items={{bufnr=base,lnum=1,text='replace'},{text='  replacement indent'}},title='replace title',idx=2})==0);record(p..' replace')
  events={};lines={};assert(set('a',{idx=1})==0);record(p..' cursor');vim.cmd(loc and'lbottom'or'cbottom');record(p..' bottom')
  events={};lines={};assert(set('r',{items={},title='empty'})==0);record(p..' empty')
  assert(set('r',{items=entries,title='refill',idx=1})==0);record(p..' refill')
  if not loc then
   vim.cmd('tabnew');vim.cmd('copen');assert(set('a',{title='all tab title'})==0);record(p..' all tabs');vim.cmd('cclose');vim.cmd('tabclose')
  end
  vim.cmd(loc and'lclose'or'cclose');vim.api.nvim_set_current_win(parent);events={};lines={};assert(set('r',{items=entries,title='hidden buffer'})==0);record(p..' hidden replace')
  vim.cmd(loc and'lopen'or'copen');record(p..' reopen');observing=false;vim.api.nvim_buf_clear_namespace(qbuf,ns,0,-1)
  vim.cmd(loc and'lclose'or'cclose');vim.api.nvim_set_current_win(parent);phase='plain';set('f',vim.empty_dict())
 end
end
vim.api.nvim_del_augroup_by_id(group)
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
