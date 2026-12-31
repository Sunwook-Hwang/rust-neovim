local rows={}
local function run(cmd)
  local ok,msg=pcall(vim.cmd,cmd)
  rows[#rows+1]={cmd,ok,tostring(msg):match('E%d+') or '',vim.fn.argv(),vim.fn.argidx(),
                 vim.fn.bufname('%'),vim.fn.winnr('$'),vim.fn.tabpagenr('$'),
                 vim.wo.scrollbind,vim.wo.cursorbind,vim.fn.arglistid()}
end
for _,name in ipairs({'first','second','third','other','space name'}) do vim.fn.writefile({name},name) end
vim.o.hidden=true
for _,cmd in ipairs({'argument','argdelete','args first second third','previous','last','next',
                     'argument 2','first','snext','setlocal scrollbind cursorbind','srewind',
                     'slast','only','tab argument 2','tabclose','arglocal','argadd new1 new2',
                     '0argadd prefix','argedit space\\ name','argdelete new*','1,2argdelete',
                     'argglobal','%argdelete','argdelete','argedit first','args first second third',
                     'set nohidden','call setline(1,"modified")','next','next!',
                     'setlocal winfixbuf','next','next!','setlocal nowinfixbuf','rewind!',
                     'set hidden','args first second third','edit other','previous',
                     'arglocal first other','argglobal','last'}) do run(cmd) end
vim.api.nvim_create_autocmd('BufEnter',{once=true,pattern='*event-target',callback=function()
  vim.g.arg_enter_state={vim.fn.argidx(),vim.fn.argv()}
end})
run('argedit event-target')
rows[#rows+1]={'enter',vim.g.arg_enter_state}
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
