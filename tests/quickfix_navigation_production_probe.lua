local rows={}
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


local function command(s)
 local ok,err=pcall(vim.cmd,s);return{ok,ok and '' or tostring(err):gsub('0x[%da-fA-F]+','<address>')}
end

for _,loc in ipairs({false,true})do
 local prefix=loc and 'l' or 'c'
 for _,suffix in ipairs({'history','older','newer','first','last','rewind','next','previous','Next','nfile','pfile','Nfile','above','below','before','after'})do
  for _,n in ipairs({'','0','1','2','99'})do reset(loc);capture(suffix..n,command(prefix..suffix..' '..n))end
 end
 for _,n in ipairs({'0','1','2','99'})do reset(loc);capture('history address '..n,command(n..prefix..'history'))end
 for _,suffix in ipairs({'do','fdo'})do
  for _,range in ipairs({'','1','2','1,3','99'})do reset(loc);capture('do range '..range..suffix,command(range..prefix..suffix..' echo line(".")'))end
 end
 for _,split in ipairs({false,true})do reset(loc);vim.cmd(prefix..'open');vim.api.nvim_win_set_cursor(0,{2,0});local f=require('ffi');f.cdef[[void qf_view_result(bool);]];f.C.qf_view_result(split);capture('quickfix buffer view '..tostring(split),{true,''})end
 reset(loc);if loc then vim.fn.setloclist(0,{},'f')else vim.fn.setqflist({},'f')end
 for _,suffix in ipairs({'history','older','newer','first','next','below'})do capture('empty '..suffix,command(prefix..suffix))end
end
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
