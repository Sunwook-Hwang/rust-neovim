local ffi=require('ffi');ffi.cdef[[const char*reovim_qf_intake_fixture_name(int,int,int);void reovim_qf_intake_fixture(int,int,int,const char*,int,int,int,int);int reovim_qf_intake_fixture_state(int);int reovim_qf_intake_fixture_busy(void);]]
local lib=ffi.load(os.getenv('REOVIM_QF_NAV_LIBRARY'));_G.__qf_intake_fixture_library=lib;local mode=tonumber(os.getenv('REOVIM_QF_NAV_MODE'));local rows={}
local function call(op,slot,arg,count,first,last,force)lib.reovim_qf_intake_fixture(mode,op,slot,arg or '',count or 0,first or 1,last or 1,force or 0)end
-- Native intake can call Lua autocommands; use interpreted FFI for this functional fixture.
jit.off(call,true)
local function capture(label,ret)
 local wins={};for _,t in ipairs(vim.api.nvim_list_tabpages())do
  for _,w in ipairs(vim.api.nvim_tabpage_list_wins(t))do local b=vim.api.nvim_win_get_buf(w)
   wins[#wins+1]={t,w,b,vim.api.nvim_win_get_cursor(w),vim.api.nvim_win_get_height(w),vim.api.nvim_win_get_width(w),vim.fn.getwinvar(w,'quickfix_title'),vim.wo[w].scrollbind,vim.wo[w].cursorbind,vim.wo[w].winfixheight,vim.wo[w].diff,vim.bo[b].buftype,vim.bo[b].bufhidden,vim.bo[b].swapfile,vim.wo[w].foldmethod,vim.api.nvim_buf_get_lines(b,0,-1,false),vim.fn.getloclist(w,{id=0,size=0,filewinid=0,winid=0})}
  end
 end
 local state={};for i=0,5 do state[#state+1]=tonumber(lib.reovim_qf_intake_fixture_state(i))end
 rows[#rows+1]={label,ret,state,tonumber(lib.reovim_qf_intake_fixture_busy()),vim.o.errorfile,vim.api.nvim_get_current_win(),vim.api.nvim_get_current_buf(),vim.o.switchbuf,wins,vim.fn.getqflist({id=0,idx=0,size=0}),vim.fn.getloclist(0,{id=0,idx=0,size=0}),vim.fn.execute('messages')}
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

for group=0,2 do for slot=0,18 do local p=lib.reovim_qf_intake_fixture_name(mode,group,slot);rows[#rows+1]={'name',group,slot,p==nil and '<NULL>'or ffi.string(p)}end end
for _,loc in ipairs({false,true})do
 local offset=loc and 3 or 0
 for _,encoding in ipairs({{'','latin1'},{'latin1','utf-8'},{'utf-8','latin1'},{'','utf-8'}})do reset(loc);vim.o.errorformat='%f:%l:%c:%m';vim.o.makeencoding=encoding[2];vim.bo.makeencoding=encoding[1];capture('encoding '..encoding[1]..' '..encoding[2],call(1,offset+1,'encoding-errors.txt'))end
 vim.o.makeencoding='';vim.bo.makeencoding=''
 for _,suffix in ipairs({0,1,2})do
  for _,file in ipairs({'errors.txt','missing.txt',''})do reset(loc);vim.o.errorformat='%f:%l:%c:%m';vim.o.errorfile='errors.txt';capture('file '..suffix..file,call(1,offset+suffix,file))end
  for _,arg in ipairs({'','0','99999','-1','not a number','1 trailing','1 '})do local b=reset(loc);vim.api.nvim_buf_set_lines(b,0,-1,false,{'demo.c:1:1:one','other.c:2:3:two','bad'});capture('buffer arg '..arg,call(3,6+offset+suffix,arg))end
  for _,expr in ipairs({'"demo.c:1:1:one"','["demo.c:1:1:one","other.c:2:3:two"]','[]','42','{}','v:true',"function('len')",'""','[42]','invalid('})do reset(loc);vim.o.errorformat='%f:%l:%c:%m';capture('expr '..suffix..expr,call(6,12+offset+suffix,expr))end
 end
 for _,args in ipairs({{0,0,0},{1,1,2},{1,0,2},{1,1,999},{1,3,1}})do local b=reset(loc);capture('args current',call(2,6+offset,'',unpack(args)))end
 reset(loc);local unloaded=vim.fn.bufadd('unloaded-input.txt');capture('unloaded args',call(2,6+offset,tostring(unloaded)))
 for _,last in ipairs({-99,-98})do reset(loc);capture('NULL core value',call(5,12+offset,'',0,1,last))end
 for _,op in ipairs({1,3,4,5,6})do for _,event in ipairs({'QuickFixCmdPre','QuickFixCmdPost'})do for _,action in ipairs({'title','replace','free','buffer','abort'})do
  local b,parent=reset(loc);vim.o.errorformat='%f:%l:%c:%m';vim.api.nvim_buf_set_lines(b,0,-1,false,{'demo.c:1:1:one','other.c:2:3:two'});local events={};local group=vim.api.nvim_create_augroup('QfIntakeBoundary',{clear=true})
  vim.api.nvim_create_autocmd(event,{group=group,callback=function(ev)
   events[#events+1]={ev.event,ev.match,ev.file,ev.buf,vim.api.nvim_get_current_buf()}
   if action=='buffer'then vim.cmd('enew!');return elseif action=='abort'then error('stop intake')end
   local args=loc and{0,{},action=='free'and'f'or action=='title'and'a'or'r'}or{{},action=='free'and'f'or action=='title'and'a'or'r'}
   if action=='title'then args[#args+1]={title='event title'}elseif action=='replace'then args[#args+1]={items={{filename='other.c',lnum=3,text='replaced'}}}end
   local ok,err=pcall(loc and vim.fn.setloclist or vim.fn.setqflist,unpack(args));events[#events+1]={ok,err}
  end})
  local slot=(op==1 and 0 or op==3 and 6 or 12)+offset
  capture('event '..op..event..action,call(op,slot,op==1 and'errors.txt'or op==3 and''or'"demo.c:1:1:one"'));rows[#rows+1]={'event order',events};vim.api.nvim_del_augroup_by_id(group)
 end end end
end
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
