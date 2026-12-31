local ffi=require('ffi');ffi.cdef[[void reovim_qf_navigation_fixture(int,int,int,int,int,int,int);]]
local lib=ffi.load(os.getenv('REOVIM_QF_NAV_LIBRARY'));_G.__qf_navigation_fixture_library=lib;local mode=tonumber(os.getenv('REOVIM_QF_NAV_MODE'));local rows={}
local function call(op,slot,count,first,last,force)lib.reovim_qf_navigation_fixture(mode,op,slot,count or 0,first or 1,last or 1,force or 0)end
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
 local offset=loc and 1 or 0
 for _,title in ipairs({'short','',string.rep('界 tab\t ',200)})do
  for _,width in ipairs({20,40,80,120})do
   reset(loc);vim.o.columns=width
   for i=1,3 do
    local args=loc and {0,{},' ',{items={{filename='demo.c',lnum=i,text='history'}},title=title}}or{{},' ',{items={{filename='demo.c',lnum=i,text='history'}},title=title}}
    assert((loc and vim.fn.setloclist or vim.fn.setqflist)(unpack(args))==0)
   end
   capture('history display',call(1,2+offset));capture('history message',call(0,2+offset,0,1,1,1))
  end
 end
 vim.o.columns=80
 for _,n in ipairs({-1,0,1,2,4,99})do
  reset(loc);capture('history range '..n,call(1,2+offset,1,1,n))
 end
 for _,slot in ipairs({0+offset,30+offset})do
  for _,n in ipairs({0,1,2,9})do
   reset(loc);for i=1,3 do local args=loc and {0,{},' ',{items={{filename='demo.c',lnum=i,text='age'}},title='age '..i}}or{{},' ',{items={{filename='demo.c',lnum=i,text='age'}},title='age '..i}};(loc and vim.fn.setloclist or vim.fn.setqflist)(unpack(args))end
   capture('age '..slot..' '..n,call(2,slot,1,1,n))
  end
 end
 for _,slot in ipairs({2+offset,4+offset,6+offset,8+offset,10+offset})do
  for _,n in ipairs({0,1,2,99})do for _,force in ipairs({0,1})do
   reset(loc);capture('select '..slot..' '..n,call(3,slot,1,n,n,force))
  end end
  reset(loc);capture('select default '..slot,call(3,slot))
 end
 for _,slot in ipairs({8+offset,10+offset,12+offset,14+offset,16+offset,18+offset,20+offset})do
  for _,n in ipairs({0,1,2,99})do reset(loc);capture('next '..slot..' '..n,call(4,slot,1,1,n))end
 end
 for _,slot in ipairs(loc and {26,27,28,29}or{22,23,24,25})do
  for _,line in ipairs({1,2,3,5})do for _,n in ipairs({0,1,2,99})do
   reset(loc);vim.api.nvim_win_set_cursor(0,{line,0});capture('nearby '..slot..' '..line..' '..n,call(5,slot,n==0 and 0 or 1,1,n))
  end end
  reset(loc);capture('nearby invalid',call(5,slot,1,1,0))
 end
 for _,split in ipairs({0,1})do reset(loc);vim.cmd(loc and 'lopen' or 'copen');vim.api.nvim_win_set_cursor(0,{2,0});capture('view',call(6,2+offset,0,1,1,split))end
 reset(loc);if loc then vim.fn.setloclist(0,{},'f')else vim.fn.setqflist({},'f')end
 for _,op in ipairs({1,2,3,4,5})do capture('empty '..op,call(op,op==5 and 23+4*offset or 2+offset))end
end
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
