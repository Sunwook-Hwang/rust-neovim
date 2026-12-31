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
 for _,arg in ipairs({'','1','2','1,2','-1','-2,-1','-999','+','+1','+2','0','99','1x','x','1,2 trailing'})do for _,force in ipairs({'','!'})do reset(loc);capture('list '..arg..force,command(prefix..'list'..force..' '..arg))end end
 for _,items in ipairs({{{text='  ^^^ unrecognized\n  continuation',valid=0}},{{filename='demo.c',lnum=2,end_lnum=3,col=2,end_col=4,nr=99,type='W',text='  Unicode界\n   next'}},{{module='module name',pattern='two\nnext',text='  module warning',type='E',nr=123}},{{filename='demo.c',lnum=0,text='  file indent'}},{{text='  unknown indent',valid=0},{filename='other.c',lnum=1,text='valid'}}})do
  for _,filter in ipairs({'','module','demo','two','Unicode','unrecognized','missing'})do for _,invert in ipairs({'','!'})do
   reset(loc);if loc then vim.fn.setloclist(0,items,'r')else vim.fn.setqflist(items,'r')end
   capture('filter '..filter..invert,command((filter==''and''or'filter'..invert..' /'..filter..'/ ')..prefix..'list!'))
  end end
 end
 for _,hl in ipairs({'clear','qfFileName','qfSeparator','qfLineNr'})do reset(loc);if hl=='clear'then vim.cmd('highlight clear')else vim.cmd('highlight '..hl..' ctermfg=3')end;capture('highlight '..hl,command(prefix..'list!'))end
 for _,short in ipairs({'','O'})do for _,height in ipairs({0,1,2})do
  reset(loc);vim.o.shortmess=short;vim.o.cmdheight=height
  capture('jump message',command(prefix..'first'));capture('same message',command(loc and 'll'or'cc'));capture('moved message',command(prefix..'last'))
 end end
 vim.o.cmdheight=1
 reset(loc);local items={{filename='demo.c',lnum=2,text=string.rep('long界\n  ',300),nr=2147483647,type='E'}};if loc then vim.fn.setloclist(0,items,'r')else vim.fn.setqflist(items,'r')end;capture('long jump',command(prefix..'first'));capture('long list',command(prefix..'list!'))
 reset(loc);vim.fn.setline(1,'new');vim.cmd('1delete');capture('deleted line',command(prefix..'first'))
end
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
