local rows={}
vim.o.hidden=true
vim.o.lines=50
vim.o.columns=100
for _,n in ipairs({'a','b','c','d','e','outside'}) do vim.fn.writefile({n},n) end
local events={}
vim.api.nvim_create_autocmd({'BufEnter','BufLeave','WinEnter','WinLeave'}, {callback=function(e)
  events[#events+1]={e.event,vim.fn.fnamemodify(e.file,':t')}
end})
local function run(cmd)
  events={}
  local ok,err=pcall(vim.cmd,cmd)
  local tabs={}
  for _,t in ipairs(vim.api.nvim_list_tabpages()) do
    local wins={}
    for _,w in ipairs(vim.api.nvim_tabpage_list_wins(t)) do
      local info=vim.fn.getwininfo(w)[1]
      wins[#wins+1]={vim.fn.bufname(info.bufnr),info.width,info.height,info.winrow,info.wincol,
                      vim.api.nvim_win_get_config(w).relative,vim.fn.arglistid(info.winnr,info.tabnr)}
    end
    tabs[#tabs+1]=wins
  end
  rows[#rows+1]={cmd,ok,tostring(err):match('E%d+') or '',vim.fn.tabpagenr(),vim.fn.winnr(),
                 vim.fn.argidx(),vim.fn.argv(),tabs,events}
end
run('all')
run('args a b c d')
run('2all')
run('all')
run('only')
run('edit outside')
run('vsplit b')
run('split c')
run('3all')
local buf=vim.api.nvim_create_buf(false,true)
vim.api.nvim_open_win(buf,true,{relative='editor',row=0,col=0,width=8,height=2})
run('all')
run('tab all')
run('tabfirst')
run('tab drop c a b')
run('tabonly')
run('only')
run('arglocal d c a')
run('sall')
run('tab drop e d')
run('tabonly')
run('only')
run('set nohidden')
run('edit outside')
run('call setline(1, "changed")')
run('all')
run('all!')
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
