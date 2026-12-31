-- Compare full window/tab query and context behavior through the actual editors.
local report={}
local run_dir=vim.fn.getcwd()
local function record(label,fn)
 local ok,value=pcall(fn)
 local text=type(value)=='table' and vim.json.encode(value) or tostring(value)
 text=text:gsub(vim.pesc(run_dir),'<run>')
 text=text:gsub(vim.pesc(vim.fn.getcwd()),'<cwd>')
 report[#report+1]={label,ok,(text:gsub('.',function(c)return ('%02x'):format(c:byte())end))}
end
local function eval(expr) record(expr,function()return vim.fn.eval(expr)end) end
vim.o.lines=40;vim.o.columns=120
vim.api.nvim_buf_set_lines(0,0,-1,false,{'first','  α🙂 second','third','fourth','fifth'})
vim.cmd('vsplit | split | tabnew | split | tabnext 1')
local ids=vim.api.nvim_list_wins()
for _,expr in ipairs({'winlayout()','winlayout(1)','winlayout(2)','winlayout(9)',
 'getwininfo()','gettabinfo()','gettabinfo(0)','gettabinfo(2)','gettabinfo(99)',
 'tabpagenr()','tabpagenr("$")','tabpagenr("#")','winnr()','winnr("$")','winnr("#")',
 'winnr("j")','winnr("k")','winnr("h")','winnr("l")','winnr("2j")','winnr("0l")',
 'winnr("bad")','winnr(0)','winnr([])','tabpagenr([])','winrestcmd()',
 'getwinpos()','getwinposx()','getwinposy()','getcmdwintype()',
 'wincol()','winline()','tabpagewinnr(1)','tabpagewinnr(2,"$")','tabpagewinnr(99)',
 'tabpagewinnr(1,"bad")'})do eval(expr)end
for _,nr in ipairs({-1,0,1,2,3,4,999,1000,1001,1002,1003,99999})do
 for _,name in ipairs({'winheight','winwidth','winbufnr','win_gettype','win_getid',
 'win_id2win','win_id2tabwin','win_screenpos','getwininfo'})do eval(name..'('..nr..')')end
end
for _,arg in ipairs({'[]','{}','v:true','"x"','2147483648','4294967296'})do
 for _,name in ipairs({'winheight','win_getid','win_id2win','win_screenpos','getwininfo'})do eval(name..'('..arg..')')end
end
record('restore view',function()
 vim.api.nvim_win_set_cursor(0,{2,2});local view=vim.fn.winsaveview()
 vim.fn.winrestview({lnum=4,col=99,curswant=5,topline=2,leftcol=1,skipcol=0,coladd=0})
 local changed=vim.fn.winsaveview();vim.fn.winrestview(view)
 return {view,changed,vim.fn.winsaveview()}
end)
for _,arg in ipairs({'{}','{"topline":-4,"lnum":999,"col":-2,"curswant":4}',
 '{"lnum":[],"col":"2"}','[]','v:null'})do
 record('view '..arg,function()vim.fn.winrestview(vim.fn.eval(arg));return vim.fn.winsaveview()end)
end
for _,id in ipairs(ids)do
 record('execute '..id,function()
  local current=vim.fn.win_getid();local tab=vim.fn.tabpagenr();local before=vim.fn.winsaveview()
  local out=vim.fn.win_execute(id,'echo [win_getid(), tabpagenr(), winnr()] | normal! G')
  return {out,current==vim.fn.win_getid(),tab==vim.fn.tabpagenr(),before,vim.fn.winsaveview()}
 end)
end
record('bad execute',function()return vim.fn.win_execute(99999,'echo 1')end)
record('find buffer windows',function()return vim.fn.win_findbuf(vim.fn.bufnr())end)
record('move separator',function()return {vim.fn.win_move_separator(1,3),vim.fn.winlayout(),vim.fn.getwininfo()}end)
record('move status',function()return {vim.fn.win_move_statusline(1,-2),vim.fn.getwininfo()}end)
record('cross tab resize',function()return vim.fn.win_move_separator(ids[#ids],2)end)
record('split move',function()
 local wins=vim.api.nvim_tabpage_list_wins(0)
 local result=vim.fn.win_splitmove(wins[1],wins[2],{vertical=1,rightbelow=0,size=22})
 return {result,vim.fn.winlayout(),vim.fn.winrestcmd(),vim.fn.getwininfo()}
end)
record('invalid split',function()return vim.fn.win_splitmove(99999,1)end)
record('invalid split dict',function()local wins=vim.api.nvim_tabpage_list_wins(0);return vim.fn.win_splitmove(wins[1],wins[2],vim.fn.eval("[]"))end)
-- Hidden and nonfocusable floats remain addressable but affect ordinal numbering.
local buffer=vim.api.nvim_create_buf(false,true)
for _,config in ipairs({{relative='editor',row=1,col=1,width=10,height=3,focusable=false},
 {relative='editor',row=2,col=4,width=10,height=3,hide=true}})do
 local win=vim.api.nvim_open_win(buffer,false,config)
 record('float '..win,function()return {vim.fn.win_id2win(win),vim.fn.win_id2tabwin(win),vim.fn.win_gettype(win),vim.fn.getwininfo(win),vim.fn.winnr('$')}end)
 record('float goto '..win,function()local old=vim.fn.win_getid();local moved=vim.fn.win_gotoid(win);local result={moved,vim.fn.winnr(),vim.fn.win_id2win(win)};vim.fn.win_gotoid(old);return result end)
 vim.api.nvim_win_close(win,true)
end
record('snapshot help restore',function()
 vim.cmd('help help | quit');return {vim.fn.winlayout(),vim.fn.getwininfo()}
end)
-- Exercise row/column resizing, fixed-window reservations, status/winbar transitions
-- and flattening after removing leaves from mixed trees.
vim.cmd('tabonly! | only!')
for seed=1,24 do
 vim.o.lines=55;vim.o.columns=160;vim.o.winminheight=0;vim.o.winminwidth=0
 vim.o.laststatus=seed%4;vim.o.cmdheight=seed%3
 vim.cmd('only! | vsplit | split | wincmd l | split | vsplit')
 local wins=vim.api.nvim_tabpage_list_wins(0)
 for i,win in ipairs(wins)do
  vim.wo[win].winfixheight=(seed+i)%3==0;vim.wo[win].winfixwidth=(seed+i)%4==0
 end
 for step=1,12 do
  local win=wins[(seed+step)%#wins+1]
  record('resize '..seed..' '..step,function()
   vim.api.nvim_set_current_win(win)
   if step%3==0 then vim.cmd('wincmd =')
   elseif step%2==0 then vim.cmd('vertical resize '..((seed*7+step*11)%110))
   else vim.cmd('resize '..((seed*3+step*5)%36))end
   if step%4==0 then vim.fn.win_move_separator(win,step-seed)end
   if step%5==0 then vim.fn.win_move_statusline(win,seed-step)end
   return {vim.fn.winlayout(),vim.fn.getwininfo(),vim.fn.winsaveview()}
  end)
 end
 record('winbar '..seed,function()
  vim.o.winbar='frame';local bar=vim.fn.getwininfo();vim.o.winbar='';return {bar,vim.fn.getwininfo()}
 end)
 record('close tree '..seed,function()
  vim.api.nvim_win_close(wins[2],true);vim.api.nvim_win_close(wins[4],true)
  return {vim.fn.winlayout(),vim.fn.getwininfo(),vim.fn.winrestcmd()}
 end)
end
vim.o.winminheight=1;vim.o.winminwidth=1;vim.o.laststatus=2;vim.o.cmdheight=1
record('buffer cursor correction',function()
 vim.cmd('only! | vsplit | split')
 vim.api.nvim_buf_set_lines(0,0,-1,false,{'a','b','c','d','e'})
 for _,w in ipairs(vim.api.nvim_tabpage_list_wins(0))do vim.api.nvim_win_set_cursor(w,{5,0})end
 vim.api.nvim_buf_set_lines(0,1,-1,false,{})
 return {vim.fn.getwininfo(),vim.fn.getcurpos()}
end)
record('local directory execute',function()
 local base=vim.fn.getcwd();local one=base..'/one';local two=base..'/two'
 vim.fn.mkdir(one,'p');vim.fn.mkdir(two,'p');vim.o.autochdir=false
 vim.cmd('lcd '..vim.fn.fnameescape(one));local current=vim.fn.win_getid()
 local other=vim.api.nvim_tabpage_list_wins(0)[1]
 if other==current then other=vim.api.nvim_tabpage_list_wins(0)[2]end
 local out=vim.fn.win_execute(other,'lcd '..vim.fn.fnameescape(two)..' | echo getcwd()')
 return {out,vim.fn.getcwd(),vim.fn.win_getid()==current}
end)
record('autochdir execute',function()
 local base=vim.fn.getcwd();vim.cmd('file '..vim.fn.fnameescape(base..'/sample.lua'))
 vim.o.autochdir=true;local current=vim.fn.win_getid();local before=vim.fn.getcwd()
 local other=vim.api.nvim_tabpage_list_wins(0)[1]
 if other==current then other=vim.api.nvim_tabpage_list_wins(0)[2]end
 local out=vim.fn.win_execute(other,'echo [getcwd(), expand("%:p")]')
 local after=vim.fn.getcwd();vim.o.autochdir=false
 return {out,before,after,vim.fn.win_getid()==current}
end)
record('execute closes target',function()
 local current=vim.fn.win_getid();local other=vim.api.nvim_tabpage_list_wins(0)[1]
 if other==current then other=vim.api.nvim_tabpage_list_wins(0)[2]end
 local out=vim.fn.win_execute(other,'close!')
 return {out,vim.fn.win_getid()==current,vim.fn.winlayout()}
end)
-- Exercise viewport resizing with wrapping, folds and a long buffer.
vim.cmd('tabonly! | only! | enew!')
local lines={}
for n=1,500 do lines[n]=('line %04d '):format(n)..string.rep('abcd α🙂 ',12)end
vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
vim.cmd('setlocal foldmethod=manual | 150,170fold | 300,320fold')
vim.cmd('vsplit | split')
for _,keep in ipairs({'cursor','screen','topline'})do
 for _,wrap in ipairs({false,true})do
  vim.o.splitkeep=keep;vim.wo.wrap=wrap;vim.wo.foldcolumn='auto:3'
  vim.api.nvim_win_set_cursor(0,{220,60});vim.cmd('normal! zz')
  for _,size in ipairs({{55,140},{30,70},{45,115},{40,120}})do
   record('viewport '..keep..' '..tostring(wrap)..' '..size[1]..'x'..size[2],function()
    vim.o.lines=size[1];vim.o.columns=size[2]
    vim.cmd('resize '..math.max(3,math.floor(size[1]/3))..' | vertical resize '..math.max(8,math.floor(size[2]/3)))
    return {vim.fn.winsaveview(),vim.fn.winlayout(),vim.fn.getwininfo(),vim.wo.scroll,
     vim.fn.winnr('2j'),vim.fn.winnr('2k'),vim.fn.winnr('2h'),vim.fn.winnr('2l')}
   end)
  end
 end
end
for _,layout in ipairs({'split | split | split','vsplit | vsplit | vsplit','vsplit | split','split | vsplit'})do
 for _,action in ipairs({'wincmd x','2wincmd x','wincmd r','wincmd R','2wincmd r','wincmd J','wincmd K','wincmd H','wincmd L'})do
  vim.cmd('tabonly! | only! | enew!');vim.o.splitkeep='cursor'
  vim.cmd(layout)
  record('move '..layout..' '..action,function()
   vim.cmd(action)
   return {vim.fn.winlayout(),vim.fn.getwininfo(),vim.fn.winnr(),vim.fn.winrestcmd()}
  end)
 end
end
for _,width in ipairs({0,20,80})do
 vim.bo.textwidth=width
 for _,value in ipairs({'','0','1,2,2,80','+1,-1,+0','-100,+10','80,','x','+','1,,2','2147483647','1,3,2,1'})do
  record('colorcolumn '..width..' '..value,function()
   local ok,err=pcall(function()vim.wo.colorcolumn=value end)
   return {ok,ok and vim.wo.colorcolumn or tostring(err)}
  end)
 end
end
-- Lifecycle controllers: tab creation/closure, buffer changes and callback reentry.
for _,keep in ipairs({'cursor','screen','topline'}) do
 for _,status in ipairs({0,1,2,3}) do
  record('lifecycle '..keep..' '..status,function()
   vim.cmd('tabonly! | only! | enew!')
   vim.o.splitkeep=keep;vim.o.laststatus=status;vim.o.winminheight=0;vim.o.winminwidth=0
   vim.o.winheight=1;vim.o.winwidth=1;vim.o.cmdheight=1
   vim.cmd('split | vsplit | tabnew | tabprevious | wincmd T | tabprevious | tabnext | tabclose')
   return {vim.fn.winlayout(),vim.fn.gettabinfo(),vim.fn.getwininfo(),vim.fn.winnr()}
  end)
 end
end
for _,command in ipairs({'wincmd s','wincmd v','3wincmd n','wincmd w','2wincmd w',
 'wincmd W','wincmd t','wincmd b','wincmd p','wincmd j','wincmd k','wincmd h','wincmd l',
 '2wincmd +','3wincmd -','8wincmd _','2wincmd >','3wincmd <','25wincmd |','wincmd gt','wincmd gT','wincmd c','wincmd o'}) do
 record('window controller '..command,function()
  vim.cmd('tabonly! | only! | enew! | split | vsplit | tabnew | tabprevious')
  vim.cmd(command)
  return {vim.fn.winlayout(),vim.fn.gettabinfo(),vim.fn.getwininfo(),vim.fn.winnr()}
 end)
end
for _,event in ipairs({'BufLeave','WinLeave','WinClosed','TabClosedPre','TabClosed','WinNew','TabNew'}) do
 record('callback lifecycle '..event,function()
  vim.cmd('tabonly! | only! | enew! | split')
  local events={};local busy=false
  local group=vim.api.nvim_create_augroup('reovim_lifecycle_probe',{clear=true})
  vim.api.nvim_create_autocmd(event,{group=group,callback=function(args)
   events[#events+1]={args.event,args.match,vim.fn.tabpagenr(),vim.fn.winnr()}
   if not busy then busy=true;pcall(vim.cmd,'wincmd =');busy=false end
  end})
  local ok,err=pcall(vim.cmd,'tabnew | tabclose | close')
  vim.api.nvim_del_augroup_by_id(group)
  return {ok,ok and '' or tostring(err),events,vim.fn.winlayout(),vim.fn.getwininfo()}
 end)
end
for _,which in ipairs({'current','other','cross-tab'}) do
 record('set buffer '..which,function()
  vim.cmd('tabonly! | only! | enew! | split')
  local window=vim.api.nvim_get_current_win()
  if which=='other' then vim.cmd('wincmd w') elseif which=='cross-tab' then vim.cmd('tabnew') end
  local before=vim.api.nvim_get_current_win();local target=vim.api.nvim_create_buf(true,false)
  vim.api.nvim_buf_set_lines(target,0,-1,false,{'replacement','second'})
  vim.api.nvim_win_set_buf(window,target)
  return {vim.api.nvim_get_current_win()==before,vim.api.nvim_win_get_buf(window)==target,
   vim.fn.gettabinfo(),vim.fn.getwininfo(window)}
 end)
end
for _,scope in ipairs({'global','window','tab','autochdir','callback'}) do
 record('directory switching '..scope,function()
  vim.o.autochdir=false
  vim.cmd('tabonly! | only! | enew!')
  vim.cmd('cd '..vim.fn.fnameescape(run_dir))
  local one=run_dir..'/switch-one';local two=run_dir..'/switch-two'
  vim.fn.mkdir(one,'p');vim.fn.mkdir(two,'p')
  local first=vim.api.nvim_get_current_win()
  vim.cmd('vsplit | enew!')
  local second=vim.api.nvim_get_current_win()
  local events={}
  local group=vim.api.nvim_create_augroup('reovim_directory_switch',{clear=true})
  vim.api.nvim_create_autocmd({'DirChangedPre','DirChanged','WinEnter'}, {group=group,callback=function(args)
   events[#events+1]={args.event,args.match,vim.deepcopy(vim.v.event)}
  end})
  if scope=='window' then vim.cmd('lcd '..vim.fn.fnameescape(one))
  elseif scope=='tab' then vim.cmd('tcd '..vim.fn.fnameescape(one));vim.cmd('tabnew')
  elseif scope=='autochdir' then
   vim.api.nvim_set_current_win(first);vim.cmd('file '..vim.fn.fnameescape(one..'/one.py'))
   vim.api.nvim_set_current_win(second);vim.cmd('file '..vim.fn.fnameescape(two..'/two.py'))
   vim.o.autochdir=true
  elseif scope=='callback' then
   vim.api.nvim_create_autocmd('WinEnter',{group=group,callback=function()
    vim.cmd('lcd '..vim.fn.fnameescape(vim.api.nvim_get_current_win()==first and one or two))
   end})
  end
  local directories={}
  for _=1,3 do
   vim.api.nvim_set_current_win(first);directories[#directories+1]=vim.fn.getcwd()
   vim.api.nvim_set_current_win(second);directories[#directories+1]=vim.fn.getcwd()
  end
  if scope=='tab' then vim.cmd('tabprevious');directories[#directories+1]=vim.fn.getcwd() end
  local result={directories,events,vim.fn.haslocaldir(),vim.fn.win_getid()==second}
  vim.api.nvim_del_augroup_by_id(group);vim.o.autochdir=false
  vim.cmd('cd '..vim.fn.fnameescape(run_dir))
  return result
 end)
end
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(report));f:close()
vim.cmd('qa!')
