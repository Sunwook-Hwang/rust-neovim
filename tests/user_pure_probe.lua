-- User command callback argument and completion metadata contracts only.
local rows={}
local callback_rows={}
vim.api.nvim_create_user_command('RustArgs',function(args)
 callback_rows[#callback_rows+1]={args.args,args.fargs,args.bang,args.line1,args.line2,args.count,args.reg}
end,{nargs='*',bang=true})
for _,arg in ipairs({'','one','one two','  one  two  ','one\ttwo','one\\ two three','one\\\\ two','one\\\ttwo','unicode 中 é','trailing\\','escape\\ '})do
 vim.cmd('RustArgs '..arg)
end
rows[#rows+1]={'arguments',callback_rows}
for index,value in ipairs({'file','buffer','command','function','custom,RustComplete','customlist,RustComplete','unknown',''})do
 local name='RustType'..index
 local ok,err=pcall(vim.api.nvim_create_user_command,name,'echo 1',{nargs='*',complete=value})
 rows[#rows+1]={value,ok,ok and vim.api.nvim_get_commands({builtin=false})[name]or tostring(err)}
end
rows[#rows+1]={'flags',vim.fn.getcompletion('command -','cmdline')}
rows[#rows+1]={'nargs',vim.fn.getcompletion('command -nargs=','cmdline')}
rows[#rows+1]={'complete',vim.fn.getcompletion('command -complete=','cmdline')}
for _,name in ipairs({'GoodName','Bad-Name','9Name','Lowercase','Name_','名前'})do
 local ok,err=pcall(vim.api.nvim_create_user_command,name,'echo 1',{})
 rows[#rows+1]={'name',name,ok,ok and '' or tostring(err)}
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
