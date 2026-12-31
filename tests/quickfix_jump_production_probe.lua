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
 for _,from in ipairs({'file','quickfix'})do
  for _,switch in ipairs({'','split','vsplit','newtab','uselast','useopen','usetab'})do
   for _,fixed in ipairs({false,true})do
    reset(loc);vim.wo.winfixbuf=fixed;vim.o.switchbuf=switch;if from=='quickfix'then vim.cmd(prefix..'open')end
    for _,suffix in ipairs({'first','next','previous','last','next','rewind'})do capture(from..switch..tostring(fixed)..suffix,command(prefix..suffix))end
   end
  end
 end
 for _,force in ipairs({'','!'})do
  for _,number in ipairs({0,1,2,3,999})do reset(loc);vim.wo.winfixbuf=true;capture('index '..number..force,command((loc and 'll' or 'cc')..force..' '..number))end
 end
 for _,line in ipairs({-1,0,1,3,99999})do
  for _,col in ipairs({0,1,3,10,999})do
   for _,visual in ipairs({0,1})do
    local b,parent=reset(loc);local item={bufnr=b,lnum=line,col=col,vcol=visual,text='visual column'}
    if loc then vim.fn.setloclist(parent,{item},'r')else vim.fn.setqflist({item},'r')end
    capture('visual position '..line..':'..col..':'..visual,command(prefix..'first'))
   end
  end
 end
 for _,opts in ipairs({{lnum=0,col=0},{lnum=999,col=999},{lnum=3,col=5,vcol=1},{lnum=3,col=5,vcol=0},{pattern='two'},{pattern='missing'},{pattern='['}})do
  local b,parent=reset(loc);opts.bufnr=b;opts.text='position';local items={opts};if loc then vim.fn.setloclist(parent,items,'r')else vim.fn.setqflist(items,'r')end
  capture('position '..vim.inspect(opts),command(prefix..'first'))
 end
 for _,event in ipairs({'WinEnter','BufEnter','BufReadPost','BufWinEnter'})do
  for _,action in ipairs({'title','replace','free','switchbuf'})do
   local b,parent=reset(loc);local events={};local done=false;local group=vim.api.nvim_create_augroup('QfJumpBoundary',{clear=true})
   vim.api.nvim_create_autocmd(event,{group=group,callback=function(ev)
    if done then return end;done=true;events[#events+1]={ev.event,ev.buf,vim.api.nvim_get_current_win()}
    if action=='switchbuf'then vim.o.switchbuf='useopen';return end
    local args={{},action=='free'and'f'or action=='title'and'a'or'r'}
    if action=='title'then args[#args+1]={title='from event'}elseif action=='replace'then args[#args+1]={items={{filename='other.c',lnum=3,text='replaced'}}}end
    if loc then table.insert(args,1,0)end
    local ok,err=pcall(loc and vim.fn.setloclist or vim.fn.setqflist,unpack(args));events[#events+1]={ok,ok and err or tostring(err):gsub('0x[%da-fA-F]+','<address>')}
   end})
   capture('event '..event..action,command(prefix..'last'));rows[#rows+1]={'event order',events};vim.api.nvim_del_augroup_by_id(group)
  end
 end
 reset(loc);if loc then vim.fn.setloclist(0,{},'r')else vim.fn.setqflist({},'r')end;capture('empty',command(prefix..'first'))
end
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
