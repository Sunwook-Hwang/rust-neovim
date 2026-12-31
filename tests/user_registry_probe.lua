-- Registry ownership/metadata/completion contracts with actual Native Lua references.
local rows,events={},{}
local function metadata()
 local result={}
 for _,scope in ipairs({false,true})do
  local commands=scope and vim.api.nvim_buf_get_commands(0,{}) or vim.api.nvim_get_commands({builtin=false})
  for name,command in pairs(commands)do
   if name:match('^RustReg')then result[#result+1]={scope,name,command.definition,command.nargs,command.bang,command.bar,command.register,command.range,command.count,type(command.complete)=='function' and 'lua-completion' or command.complete,command.complete_arg,type(command.callback)=='function'} end
  end
 end
 table.sort(result,function(a,b)return (tostring(a[1])..a[2])<(tostring(b[1])..b[2])end)
 return result
end
local function create(name,local_command,value,options)
 options=options or {};local fn=local_command and function()vim.api.nvim_buf_create_user_command(0,name,value,options)end or function()vim.api.nvim_create_user_command(name,value,options)end
 local ok,err=pcall(fn);rows[#rows+1]={'create',name,local_command,ok,ok and metadata()or tostring(err)}
end
for _,name in ipairs({'RustRegZeta','RustRegAlpha','RustRegMiddle','RustRegAl','RustRegAlpha2'})do create(name,false,'echo 1',{nargs='*'})end
create('RustRegAlpha',false,'echo 2',{force=false})
create('RustRegAlpha',false,function(args)events[#events+1]={'global',args.args}end,{force=true,nargs='*',complete=function()return {'choice'}end,preview=function()return 0 end})
create('RustRegAlpha',false,function()events[#events+1]={'rejected callback'}end,{force=false,nargs='*',complete=function()return {'rejected'}end,preview=function()return 0 end})
create('RustRegAlpha',true,function(args)events[#events+1]={'local',args.args}end,{nargs='*'})
create('RustRegLocal',true,'echo 3')
rows[#rows+1]={'names',vim.fn.getcompletion('RustReg','command')}
for _,code in ipairs({'RustRegAlpha one two','delcommand -buffer RustRegAlpha','RustRegAlpha three','delcommand -buffer RustRegAlpha','delcommand RustRegMiddle','delcommand RustRegMissing','delcommand -buffer RustRegLocal'})do
 local ok,err=pcall(vim.cmd,code);rows[#rows+1]={code,ok,ok and metadata()or tostring(err)}
end
rows[#rows+1]={'events',events}
rows[#rows+1]={'names after',vim.fn.getcompletion('RustReg','command')}
vim.cmd('comclear');collectgarbage('collect')
rows[#rows+1]={'clear',metadata(),vim.fn.getcompletion('RustReg','command')}
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close()
vim.cmd('qa!')
