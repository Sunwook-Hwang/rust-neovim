local ffi=require('ffi');ffi.cdef[[int reovim_qf_jump_fixture(int,int,int,int,int,int,int,int,int,int,const char*);]]
local lib=ffi.load(os.getenv('REOVIM_QF_JUMP_LIBRARY'));_G.__qf_jump_fixture_library=lib;local mode=tonumber(os.getenv('REOVIM_QF_JUMP_MODE'));local rows={};local trace=''
local function call(op,loc,n,d,force,new,kind,col,visual,pattern)
 vim.fn.writefile({trace,table.concat({op,tostring(loc),n or 0,d or 0,force or 0,tostring(new),kind or 0,col or 0,visual or 0,tostring(pattern)},' ')},os.getenv('REOVIM_REPORT')..'.progress')
 return tonumber(lib.reovim_qf_jump_fixture(mode,op,loc and 1 or 0,n or 0,d or 0,force or 0,new and 1 or 0,kind or 0,col or 0,visual or 0,pattern))
end
-- This fixture can re-enter Lua through editor callbacks. Keep its FFI call
-- interpreted; JIT-mode observations are preserved separately in round35.
jit.off(call, true)
local function capture(label,ret)
 local wins={};for _,t in ipairs(vim.api.nvim_list_tabpages())do
  for _,w in ipairs(vim.api.nvim_tabpage_list_wins(t))do local b=vim.api.nvim_win_get_buf(w)
   wins[#wins+1]={t,w,b,vim.api.nvim_win_get_cursor(w),vim.api.nvim_win_get_height(w),vim.api.nvim_win_get_width(w),vim.fn.getwinvar(w,'quickfix_title'),vim.wo[w].scrollbind,vim.wo[w].cursorbind,vim.wo[w].winfixheight,vim.wo[w].diff,vim.bo[b].buftype,vim.bo[b].bufhidden,vim.bo[b].swapfile,vim.wo[w].foldmethod,vim.api.nvim_buf_get_lines(b,0,-1,false),vim.fn.getloclist(w,{id=0,size=0,filewinid=0,winid=0})}
  end
 end
 rows[#rows+1]={label,ret,vim.api.nvim_get_current_win(),vim.api.nvim_get_current_buf(),vim.o.switchbuf,wins,vim.fn.getqflist({id=0,idx=0,size=0}),vim.fn.getloclist(0,{id=0,idx=0,size=0}),vim.fn.execute('messages')}
end
local function reset(loc)
 for _,w in ipairs(vim.api.nvim_list_wins())do vim.wo[w].winfixbuf=false end
 vim.cmd('silent! tabonly!');vim.cmd('silent! only!');vim.cmd('enew!');vim.o.switchbuf='';vim.o.winminheight=1;vim.o.winminwidth=1
 local b=vim.fn.bufnr('demo.c');if b<0 then b=vim.fn.bufadd('demo.c')end;vim.fn.bufload(b);vim.api.nvim_set_current_buf(b);vim.bo[b].buftype='';vim.bo[b].bufhidden='';vim.bo[b].swapfile=false
 local parent=vim.api.nvim_get_current_win();vim.wo.scrollbind=true;vim.wo.cursorbind=true;vim.wo.diff=false;vim.wo.foldmethod='manual'
 vim.fn.setqflist({},'f');pcall(vim.fn.setloclist,parent,{},'f')
 local items={{bufnr=b,lnum=1,text='first'},{filename='other.c',lnum=2,text='other'},{bufnr=b,lnum=3,text='last'}}
 if loc then assert(vim.fn.setloclist(parent,{},' ',{items=items,title='location title',idx=2})==0)else assert(vim.fn.setqflist({},' ',{items=items,title='quick title',idx=2})==0)end
 return b,parent
end

for _,loc in ipairs({false,true})do
 for op=0,8 do
  for _,from in ipairs({'file','quickfix'})do
   for _,new in ipairs({false,true})do
    local b=reset(loc);if from=='quickfix'then vim.cmd(loc and 'lopen' or 'copen')end
    local n=op==1 and b or op==2 and 3 or 2
    capture('parent '..op..from,call(op,loc,n,0,0,new,0,5,0))
   end
  end
 end
 for _,line in ipairs({-1,0,1,3,99999})do
  for _,col in ipairs({0,1,3,10,999})do
   for _,visual in ipairs({0,1,2})do reset(loc);capture('goto line',call(2,loc,line,0,0,false,0,col,visual))end
  end
 end
 for _,pattern in ipairs({'two','missing','^\\t','界','['})do reset(loc);capture('goto pattern',call(2,loc,3,0,0,false,0,0,0,pattern))end
 for _,direction in ipairs({0,1,-1,3,-3})do
  for _,number in ipairs({0,1,2,99})do
   local b=reset(loc);vim.o.switchbuf='split';capture('jump direction/index',call(6,loc,number,direction))
  end
 end
 for _,force in ipairs({0,1})do
  for _,op in ipairs({3,4,6,8})do
   reset(loc);vim.wo.winfixbuf=true;capture('fixed buffer',call(op,loc,2,0,force))
  end
 end
 for _,op in ipairs({0,3,4,5,6})do
  reset(loc);capture('help type',call(op,loc,1,0,0,false,1))
 end
 for _,event in ipairs({'WinEnter','BufEnter','BufReadPost','BufWinEnter'})do
  for _,action in ipairs({'title','replace','free','switchbuf'})do
   reset(loc);trace='event '..event..' '..action..' '..tostring(loc);local events={};local done=false;local group=vim.api.nvim_create_augroup('QfJumpBoundary',{clear=true})
   vim.api.nvim_create_autocmd(event,{group=group,callback=function(ev)
    if done then return end;done=true;events[#events+1]={ev.event,ev.buf,vim.api.nvim_get_current_win()}
    local setter=loc and vim.fn.setloclist or vim.fn.setqflist;local args=loc and{0,{},action=='free'and'f'or'r'}or{{},action=='free'and'f'or'r'}
    if action=='title'then args[loc and 3 or 2]='a';args[#args+1]={title='from event'}
    elseif action=='replace'then args[#args+1]={items={{filename='other.c',lnum=3,text='replaced'}}}
    elseif action=='switchbuf'then vim.o.switchbuf='useopen';return end
    local ok,err=pcall(setter,unpack(args));events[#events+1]={ok,ok and err or tostring(err)}
   end})
   capture('event '..event..action,call(6,loc,2));rows[#rows+1]={'event order',events};vim.api.nvim_del_augroup_by_id(group)
  end
 end
end
vim.fn.writefile({'finished cases'},os.getenv('REOVIM_REPORT')..'.progress')
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close();vim.fn.writefile({'finished serialization'},os.getenv('REOVIM_REPORT')..'.progress')
vim.cmd('qa!')
