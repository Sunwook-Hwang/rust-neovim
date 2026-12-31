local ffi=require('ffi');ffi.cdef[[void reovim_qf_display_fixture(int,int,int,const char*,int,int,int,int,int,int);const char*reovim_qf_display_io(void);int reovim_qf_display_state(int);]]
local lib=ffi.load(os.getenv('REOVIM_QF_NAV_LIBRARY'));_G.__qf_display_fixture_library=lib;local mode=tonumber(os.getenv('REOVIM_QF_NAV_MODE'));local rows={}
local function call(op,loc,arg,force,index,selected,same,scrolled,scroll)lib.reovim_qf_display_fixture(mode,op,loc and 1 or 0,arg or '',force or 0,index or 1,selected or 0,same or 0,scrolled or 0,scroll or 0)end
local function capture(label,ret)
 local wins={};for _,t in ipairs(vim.api.nvim_list_tabpages())do
  for _,w in ipairs(vim.api.nvim_tabpage_list_wins(t))do local b=vim.api.nvim_win_get_buf(w)
   wins[#wins+1]={t,w,b,vim.api.nvim_win_get_cursor(w),vim.api.nvim_win_get_height(w),vim.api.nvim_win_get_width(w),vim.fn.getwinvar(w,'quickfix_title'),vim.wo[w].scrollbind,vim.wo[w].cursorbind,vim.wo[w].winfixheight,vim.wo[w].diff,vim.bo[b].buftype,vim.bo[b].bufhidden,vim.bo[b].swapfile,vim.wo[w].foldmethod,vim.api.nvim_buf_get_lines(b,0,-1,false),vim.fn.getloclist(w,{id=0,size=0,filewinid=0,winid=0})}
  end
 end
 local state={};for i=0,6 do state[#state+1]=tonumber(lib.reovim_qf_display_state(i))end
 rows[#rows+1]={label,ret,ffi.string(lib.reovim_qf_display_io()),state,vim.api.nvim_get_current_win(),vim.api.nvim_get_current_buf(),vim.o.switchbuf,wins,vim.fn.getqflist({id=0,idx=0,size=0}),vim.fn.getloclist(0,{id=0,idx=0,size=0}),vim.fn.execute('messages')}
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
 for _,arg in ipairs({'','1','2','1,2','-1','-2,-1','-999','+','+1','+2','0','99','1x','x','1,2 trailing'})do
  for _,force in ipairs({0,1})do reset(loc);capture('list '..arg..' '..force,call(0,loc,arg,force))end
 end
 for _,items in ipairs({{{text='  ^^^ unrecognized\n  continuation',valid=0}},{{filename='demo.c',lnum=2,end_lnum=3,col=2,end_col=4,nr=99,type='W',text='  Unicode界\n   next'}},{{module='module name',pattern='two\nnext',text='  module warning',type='E',nr=123}},{{filename='demo.c',type=1,lnum=3,text='help path'}},{{filename='demo.c',lnum=0,text='  file indent'}},{{text='  unknown indent',valid=0},{filename='other.c',lnum=1,text='valid'}}})do
  for _,filter in ipairs({'','module','demo','two','Unicode','unrecognized','missing'})do
   reset(loc);if loc then vim.fn.setloclist(0,items,'r')else vim.fn.setqflist(items,'r')end
   if filter~=''then local prefix=loc and 'l' or 'c';local ok,err=pcall(vim.cmd,'filter /'..filter..'/ '..prefix..'list!');capture('filter '..filter,{ok,ok and ''or tostring(err)})else capture('formatted list',call(0,loc,'',1))end
   for _,selected in ipairs({0,1})do capture('direct entry',call(1,loc,'',0,1,selected))end
  end
 end
 for _,same in ipairs({0,1})do for _,short in ipairs({'','O'})do
  reset(loc);vim.o.shortmess=short;capture('jump scroll',call(2,loc,'',0,2,0,same))
 end end
 reset(loc);local items={{filename='demo.c',lnum=2,text=string.rep('long界\n  ',300),nr=2147483647,type='E'}};if loc then vim.fn.setloclist(0,items,'r')else vim.fn.setqflist(items,'r')end;capture('long message',call(2,loc))
 reset(loc);local items={{filename='folder/demo.c',lnum=2,text='help tail'}};if loc then vim.fn.setloclist(0,items,'r')else vim.fn.setqflist(items,'r')end;capture('actual help type1',call(1,loc,'',2));
 reset(loc);if loc then vim.fn.setloclist(0,{},'f')else vim.fn.setqflist({},'f')end;capture('empty',call(0,loc))
end
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
