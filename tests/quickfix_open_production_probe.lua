local rows={}
local function capture(label,ret)
 vim.fn.writefile({label},os.getenv("REOVIM_REPORT")..".progress")
 local wins={};for _,t in ipairs(vim.api.nvim_list_tabpages())do
  for _,w in ipairs(vim.api.nvim_tabpage_list_wins(t))do local b=vim.api.nvim_win_get_buf(w)
   wins[#wins+1]={t,w,b,vim.api.nvim_win_get_cursor(w),vim.api.nvim_win_get_height(w),vim.api.nvim_win_get_width(w),vim.fn.getwinvar(w,'quickfix_title'),vim.wo[w].scrollbind,vim.wo[w].cursorbind,vim.wo[w].winfixheight,vim.wo[w].diff,vim.bo[b].buftype,vim.bo[b].bufhidden,vim.bo[b].swapfile,vim.wo[w].foldmethod,vim.api.nvim_buf_get_lines(b,0,-1,false),vim.fn.getloclist(w,{id=0,size=0,filewinid=0,winid=0})}
  end
 end
 rows[#rows+1]={label,ret,vim.api.nvim_get_current_win(),vim.api.nvim_get_current_buf(),vim.o.switchbuf,wins}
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
 local prefix=loc and 'l' or 'c'
 for _,modifier in ipairs({'','vertical ','topleft ','botright ','belowright ','aboveleft ','tab ','2tab '})do
  for _,height in ipairs({'','1','5','20'})do
   local b,parent=reset(loc)
   local ok,err=pcall(vim.cmd,modifier..height..prefix..'open');capture('open '..modifier..height,{ok,ok and '' or tostring(err)})
   vim.cmd('3'..prefix..'open');capture('resize existing',0)
   vim.cmd(prefix..'close');vim.api.nvim_set_current_win(parent);vim.cmd(prefix..'open');capture('reopen hidden',0)
  end
 end
 for _,switch in ipairs({'','uselast','useopen','usetab','split','vsplit','newtab'})do
  for _,fixed in ipairs({false,true})do
   local b,parent=reset(loc);vim.cmd('vsplit other.c');local second=vim.api.nvim_get_current_win();vim.wo.winfixbuf=fixed;vim.api.nvim_set_current_win(parent);vim.cmd(prefix..'open');vim.o.switchbuf=switch
   local ok,err=pcall(vim.cmd,prefix..'first');capture('first '..switch..tostring(fixed),{ok,ok and '' or tostring(err)})
   ok,err=pcall(vim.cmd,prefix..'next');capture('next '..switch..tostring(fixed),{ok,ok and '' or tostring(err)})
  end
 end
 for _,event in ipairs({'WinNew','WinEnter','BufEnter','FileType','BufReadPost','BufWinEnter'})do
  reset(loc);local events={};local group=vim.api.nvim_create_augroup('QfOpenBoundary',{clear=true})
  vim.api.nvim_create_autocmd(event,{group=group,callback=function(ev)events[#events+1]={ev.event,ev.buf,vim.api.nvim_get_current_win(),vim.bo.buftype};if ev.event=='FileType'then vim.wo.cursorbind=true end end})
  vim.cmd(prefix..'open');capture('callback '..event,events);vim.api.nvim_del_augroup_by_id(group)
 end
end
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close()
vim.cmd('qa!')
