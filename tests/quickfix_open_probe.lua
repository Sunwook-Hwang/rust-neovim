local ffi=require('ffi');ffi.cdef[[int reovim_qf_open_fixture(int,int,int,int,int,int,int,int);]]
local lib=ffi.load(os.getenv('REOVIM_QF_OPEN_LIBRARY'));local mode=tonumber(os.getenv('REOVIM_QF_OPEN_MODE'));local rows={}
local function call(op,loc,number,id,height,split,tab)return tonumber(lib.reovim_qf_open_fixture(mode,op,loc and 1 or 0,number or 0,id or 0,height or 4,split or 0,tab or 0))end
local function capture(label,ret)
 local wins={};for _,t in ipairs(vim.api.nvim_list_tabpages())do
  for _,w in ipairs(vim.api.nvim_tabpage_list_wins(t))do local b=vim.api.nvim_win_get_buf(w)
   wins[#wins+1]={t,w,b,vim.api.nvim_win_get_cursor(w),vim.api.nvim_win_get_height(w),vim.api.nvim_win_get_width(w),vim.fn.getwinvar(w,'quickfix_title'),vim.wo[w].scrollbind,vim.wo[w].cursorbind,vim.wo[w].winfixheight,vim.wo[w].diff,vim.bo[b].buftype,vim.bo[b].bufhidden,vim.bo[b].swapfile,vim.wo[w].foldmethod,vim.api.nvim_buf_get_lines(b,0,-1,false),vim.fn.getloclist(w,{id=0,size=0,filewinid=0,winid=0})}
  end
 end
 rows[#rows+1]={label,ret,vim.api.nvim_get_current_win(),vim.api.nvim_get_current_buf(),vim.o.switchbuf,wins}
end
local function reset(loc)
 vim.cmd('silent! tabonly!');vim.cmd('silent! only!');vim.cmd('enew!');vim.o.switchbuf='';vim.o.winminheight=1;vim.o.winminwidth=1
 local b=vim.fn.bufnr('demo.c');if b<0 then b=vim.fn.bufadd('demo.c')end;vim.fn.bufload(b);vim.api.nvim_set_current_buf(b);vim.bo[b].buftype='';vim.bo[b].bufhidden='';vim.bo[b].swapfile=false
 local parent=vim.api.nvim_get_current_win();vim.wo.scrollbind=true;vim.wo.cursorbind=true;vim.wo.diff=false;vim.wo.foldmethod='manual'
 vim.fn.setqflist({},'f');pcall(vim.fn.setloclist,parent,{},'f')
 local items={{bufnr=b,lnum=1,text='first'},{filename='other.c',lnum=2,text='other'},{bufnr=b,lnum=3,text='last'}}
 if loc then assert(vim.fn.setloclist(parent,{},' ',{items=items,title='location title',idx=2})==0)else assert(vim.fn.setqflist({},' ',{items=items,title='quick title',idx=2})==0)end
 return b,parent
end
for _,loc in ipairs({false,true})do
 for _,split in ipairs({0,2,8,16,64,128})do
  for _,height in ipairs({-1,1,5,20})do
   local b,parent=reset(loc);capture('open new',call(9,loc,b,0,height,split))
   capture('open existing resize',call(9,loc,b,0,3,split));capture('open existing default',call(9,loc,b,0,-1,split))
   vim.cmd(loc and'lclose'or'cclose');vim.api.nvim_set_current_win(parent)
   capture('reopen hidden',call(9,loc,b,0,4,split))
  end
 end
 for _,tab in ipairs({1,2})do local b=reset(loc);capture('tab open',call(9,loc,b,0,4,0,tab))end
 for _,split in ipairs({0,2,8,16})do local b=reset(loc);capture('new parent',call(8,loc,b,0,4,split));capture('goto resize',call(2,loc,b,0,6,split))end
 local b=reset(loc);capture('file split',call(6,loc,b));capture('set window options',call(7,loc,b))
 local b,parent=reset(loc);capture('missing qf window',call(2,loc,b));call(9,loc,b);vim.cmd('wincmd p');vim.cmd(loc and'lclose'or'cclose');vim.cmd('silent! bwipeout! '..(loc and vim.fn.getloclist(parent,{qfbufnr=0}).qfbufnr or vim.fn.getqflist({qfbufnr=0}).qfbufnr));capture('recreate wiped buffer',call(9,loc,b))
end
for _,switch in ipairs({'','uselast','useopen','usetab','split','vsplit','newtab'})do
 for _,target in ipairs({'first','second','missing'})do
  local b,parent=reset(false);vim.cmd('vsplit other.c');local other=vim.api.nvim_get_current_win();local second=vim.api.nvim_get_current_buf();vim.api.nvim_set_current_win(parent);call(9,false,b);vim.o.switchbuf=switch
  capture('quick file '..switch..target,call(5,false,target=='first'and b or target=='second'and second or 999999))
 end
end
for _,use in ipairs({false,true})do
 for _,target in ipairs({'first','second','missing'})do
  local b,parent=reset(true);vim.cmd('vsplit other.c');local other=vim.api.nvim_get_current_win();local second=vim.api.nvim_get_current_buf();vim.api.nvim_set_current_win(parent);call(9,true,b)
  capture('location file '..target,call(4,true,target=='first'and b or target=='second'and second or 999999,use and other or 0))
 end
end
for _,target in ipairs({'current','other tab','missing'})do
 local b=reset(false);vim.cmd('tabnew other.c');local other=vim.api.nvim_get_current_buf();vim.cmd('tabprevious');capture('tab file '..target,call(3,false,target=='current'and b or target=='other tab'and other or 999999))
end
for _,kind in ipairs({'normal','nofile','quickfix','help'})do
 reset(false);vim.bo.buftype=kind=='normal'and''or kind;capture('find normal '..kind,call(1));capture('find help '..kind,call(0))
end
local b=reset(false);vim.cmd('new');vim.bo.buftype='help';local help=vim.api.nvim_get_current_win();vim.api.nvim_set_current_win(vim.api.nvim_list_wins()[1]);capture('find help split',call(0));capture('find normal split',call(1))
-- A location-list window is not the global quickfix-window sentinel.
for _,switch in ipairs({'','uselast'})do
 local b,parent=reset(false);call(9,false,b);local global=vim.api.nvim_get_current_win();vim.api.nvim_set_current_win(parent)
 vim.fn.setloclist(parent,{},' ',{items={{bufnr=b,lnum=2,text='local'}},title='mixed'});call(9,true,b)
 vim.api.nvim_set_current_win(global);vim.o.switchbuf=switch;capture('mixed global/location sentinel '..switch,call(5,false,999999))
end
-- Preserve callback order and reads after the callbacks return without mutating owned lists.
for _,event in ipairs({'WinNew','WinEnter','BufEnter','FileType','BufReadPost','BufWinEnter'})do
 for _,loc in ipairs({false,true})do
  local b=reset(loc);local events={};local group=vim.api.nvim_create_augroup('QfOpenBoundary',{clear=true})
  vim.api.nvim_create_autocmd(event,{group=group,callback=function(ev)events[#events+1]={ev.event,ev.buf,vim.api.nvim_get_current_win(),vim.bo.buftype};if ev.event=='FileType' then vim.wo.cursorbind=true end end})
  capture('callback '..event,call(9,loc,b));rows[#rows+1]={'event order '..event,events};vim.api.nvim_del_augroup_by_id(group)
 end
end
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close()
