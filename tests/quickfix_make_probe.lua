local ffi=require('ffi');ffi.cdef[[int reovim_qf_make_fixture(int,int,int,const char*,int,int);const char*reovim_qf_make_fixture_text(void);const char*reovim_qf_make_fixture_checks(void);int reovim_qf_make_fixture_busy(void);]]
local lib=ffi.load(os.getenv('REOVIM_QF_NAV_LIBRARY'));_G.__qf_make_fixture_library=lib;local mode=tonumber(os.getenv('REOVIM_QF_NAV_MODE'));local rows={}
local function call(op,slot,arg,force,hits)return tonumber(lib.reovim_qf_make_fixture(mode,op,slot,arg or '',force or 0,hits or 0))end
-- Native make may enter Lua autocommands;interpreted FFI is for functional comparison only.
jit.off(call,true)
local function capture(label,ret)
 local wins={};for _,t in ipairs(vim.api.nvim_list_tabpages())do
  for _,w in ipairs(vim.api.nvim_tabpage_list_wins(t))do local b=vim.api.nvim_win_get_buf(w)
   wins[#wins+1]={t,w,b,vim.api.nvim_win_get_cursor(w),vim.api.nvim_win_get_height(w),vim.api.nvim_win_get_width(w),vim.fn.getwinvar(w,'quickfix_title'),vim.wo[w].scrollbind,vim.wo[w].cursorbind,vim.wo[w].winfixheight,vim.wo[w].diff,vim.bo[b].buftype,vim.bo[b].bufhidden,vim.bo[b].swapfile,vim.wo[w].foldmethod,vim.api.nvim_buf_get_lines(b,0,-1,false),vim.fn.getloclist(w,{id=0,size=0,filewinid=0,winid=0})}
  end
 end
 rows[#rows+1]={label,ret,ffi.string(lib.reovim_qf_make_fixture_text()),ffi.string(lib.reovim_qf_make_fixture_checks()),tonumber(lib.reovim_qf_make_fixture_busy()),vim.api.nvim_get_current_win(),vim.api.nvim_get_current_buf(),vim.o.switchbuf,wins,vim.fn.getqflist({id=0,idx=0,size=0}),vim.fn.getloclist(0,{id=0,idx=0,size=0}),vim.fn.execute('messages')}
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

for slot=0,6 do reset(false);capture('name',call(0,slot))end
for _,quote in ipairs({'','"',"'"})do for _,pipe in ipairs({'','>','2>&1 | tee','> %s','2> %s'})do reset(false);vim.o.shellquote=quote;vim.o.shellpipe=pipe;capture('full command '..quote..pipe,call(1,0,'echo "界 space"'))end end
vim.o.shellquote='';vim.o.shellpipe='>'
for _,pattern in ipairs({'','literal.out','#','##','a##.out','##tail','a##b##c','###'})do for _,hits in ipairs({0,1,3})do reset(false);vim.o.makeef=pattern;capture('name pattern '..pattern..hits,call(2,0,'',0,hits))end end
reset(false);vim.o.makeef='';capture('temp failure',call(2,0,'',2))
for slot=0,6 do for _,options in ipairs({{'','internal'},{'internal','external'},{'external','internal'},{'','Internal'},{'','internal extra'},{'',''}})do reset(false);vim.o.grepprg=options[2];vim.bo.grepprg=options[1];capture('internal '..slot..options[1]..options[2],call(3,slot))end end
local command='printf "demo.c:1:1:one\\nother.c:2:3:two\\n"'
for slot=0,5 do for _,force in ipairs({0,1})do
 reset(slot%2==1);vim.o.shell='/bin/sh';vim.o.shellpipe='>';vim.o.shellquote='';vim.o.makeef='fixture-error.out';vim.o.errorformat='%f:%l:%c:%m';vim.o.grepformat='%f:%l:%c:%m';vim.o.grepprg='external';vim.bo.grepprg='';capture('run '..slot..force,call(4,slot,command,force));rows[#rows+1]={'cleaned file',vim.fn.filereadable('fixture-error.out')}
end end
for slot=0,3 do
 if slot>=2 then reset(slot%2==1);vim.o.grepprg='internal';vim.bo.grepprg='';capture('internal vimgrep',call(4,slot,'/two/ demo.c'))end
end
for _,slot in ipairs({0,1,2,3,4,5})do for _,event in ipairs({'QuickFixCmdPre','QuickFixCmdPost'})do for _,action in ipairs({'title','replace','free','buffer','abort'})do
 local loc=slot%2==1;reset(loc);vim.o.shell='/bin/sh';vim.o.shellpipe='>';vim.o.makeef='fixture-error.out';vim.o.errorformat='%f:%l:%c:%m';vim.o.grepformat='%f:%l:%c:%m';vim.o.grepprg='external';vim.bo.grepprg='';local events={};local group=vim.api.nvim_create_augroup('QfMakeBoundary',{clear=true})
 vim.api.nvim_create_autocmd(event,{group=group,callback=function(ev)
  events[#events+1]={ev.event,ev.match,ev.file,ev.buf,vim.api.nvim_get_current_buf()}
  if action=='buffer'then vim.cmd('enew!');return elseif action=='abort'then error('stop make')end
  local args=loc and{0,{},action=='free'and'f'or action=='title'and'a'or'r'}or{{},action=='free'and'f'or action=='title'and'a'or'r'}
  if action=='title'then args[#args+1]={title='event title'}elseif action=='replace'then args[#args+1]={items={{filename='other.c',lnum=3,text='replaced'}}}end
  local ok,err=pcall(loc and vim.fn.setloclist or vim.fn.setqflist,unpack(args));events[#events+1]={ok,err}
 end})
 capture('event '..slot..event..action,call(4,slot,command,1));rows[#rows+1]={'event order',events};vim.api.nvim_del_augroup_by_id(group)
end end end
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
