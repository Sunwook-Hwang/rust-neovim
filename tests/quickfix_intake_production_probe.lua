local rows={}
local function capture(label,ret)
 local wins={};for _,t in ipairs(vim.api.nvim_list_tabpages())do
  for _,w in ipairs(vim.api.nvim_tabpage_list_wins(t))do local b=vim.api.nvim_win_get_buf(w)
   wins[#wins+1]={t,w,b,vim.api.nvim_win_get_cursor(w),vim.api.nvim_win_get_height(w),vim.api.nvim_win_get_width(w),vim.fn.getwinvar(w,'quickfix_title'),vim.wo[w].scrollbind,vim.wo[w].cursorbind,vim.wo[w].winfixheight,vim.wo[w].diff,vim.bo[b].buftype,vim.bo[b].bufhidden,vim.bo[b].swapfile,vim.wo[w].foldmethod,vim.api.nvim_buf_get_lines(b,0,-1,false),vim.fn.getloclist(w,{id=0,size=0,filewinid=0,winid=0})}
  end
 end
 rows[#rows+1]={label,ret,vim.api.nvim_get_current_win(),vim.api.nvim_get_current_buf(),vim.o.switchbuf,vim.o.errorfile,wins,vim.fn.getqflist({id=0,idx=0,size=0}),vim.fn.getloclist(0,{id=0,idx=0,size=0}),vim.fn.execute('messages')}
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
 local prefix=loc and'l'or'c'
 for _,encoding in ipairs({{'','latin1'},{'latin1','utf-8'},{'utf-8','latin1'},{'','utf-8'}})do reset(loc);vim.o.errorformat='%f:%l:%c:%m';vim.o.makeencoding=encoding[2];vim.bo.makeencoding=encoding[1];capture('encoding '..encoding[1]..' '..encoding[2],command(prefix..'getfile encoding-errors.txt'))end
 vim.o.makeencoding='';vim.bo.makeencoding=''
 for _,suffix in ipairs({'file','getfile','addfile'})do for _,arg in ipairs({'errors.txt','missing.txt',''})do for _,force in ipairs({'','!'})do reset(loc);vim.o.errorformat='%f:%l:%c:%m';vim.o.errorfile='errors.txt';capture(suffix..arg..force,command(prefix..suffix..force..' '..arg))end end end
 for _,suffix in ipairs({'buffer','getbuffer','addbuffer'})do
  for _,arg in ipairs({'','0','99999','-1','bad','1 trailing','1 '})do reset(loc);vim.api.nvim_buf_set_lines(0,0,-1,false,{'demo.c:1:1:one','other.c:2:3:two','bad'});vim.o.errorformat='%f:%l:%c:%m';capture(suffix..arg,command(prefix..suffix..' '..arg))end
  for _,range in ipairs({'1','1,2','0','1,99','3,1'})do reset(loc);vim.o.errorformat='%f:%l:%c:%m';capture(suffix..range,command(range..prefix..suffix))end
  reset(loc);local unloaded=vim.fn.bufadd('unloaded-input.txt');capture(suffix..' unloaded',command(prefix..suffix..' '..unloaded))
 end
 for _,suffix in ipairs({'expr','getexpr','addexpr'})do for _,expr in ipairs({'"demo.c:1:1:one"','["demo.c:1:1:one","other.c:2:3:two"]','[]','42','{}','v:true',"function('len')",'""','[42]','invalid('})do reset(loc);vim.o.errorformat='%f:%l:%c:%m';capture(suffix..expr,command(prefix..suffix..' '..expr))end end
 for _,suffix in ipairs({'file','buffer','expr'})do for _,event in ipairs({'QuickFixCmdPre','QuickFixCmdPost'})do for _,action in ipairs({'title','replace','free','buffer','abort'})do
  local b,parent=reset(loc);vim.o.errorformat='%f:%l:%c:%m';vim.api.nvim_buf_set_lines(b,0,-1,false,{'demo.c:1:1:one','other.c:2:3:two'});local events={};local group=vim.api.nvim_create_augroup('QfIntakeBoundary',{clear=true})
  vim.api.nvim_create_autocmd(event,{group=group,callback=function(ev)
   events[#events+1]={ev.event,ev.match,ev.file,ev.buf,vim.api.nvim_get_current_buf()}
   if action=='buffer'then vim.cmd('enew!');return elseif action=='abort'then error('stop intake')end
   local args=loc and{0,{},action=='free'and'f'or action=='title'and'a'or'r'}or{{},action=='free'and'f'or action=='title'and'a'or'r'}
   if action=='title'then args[#args+1]={title='event title'}elseif action=='replace'then args[#args+1]={items={{filename='other.c',lnum=3,text='replaced'}}}end
   local ok,err=pcall(loc and vim.fn.setloclist or vim.fn.setqflist,unpack(args));events[#events+1]={ok,err}
  end})
  capture('event '..suffix..event..action,command(prefix..suffix..' '..(suffix=='file'and'errors.txt'or suffix=='buffer'and''or'"demo.c:1:1:one"')));rows[#rows+1]={'event order',events};vim.api.nvim_del_augroup_by_id(group)
 end end end
end
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
