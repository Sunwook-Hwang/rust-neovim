local ffi=require('ffi')
ffi.cdef[[typedef struct buffer ExecutionBuffer;ExecutionBuffer *curbuf;bool has_autocmd(int,char*,ExecutionBuffer*);int event_name2nr(const char*,char**);]]
local rows={};local group=vim.api.nvim_create_augroup('execution-production',{clear=true})
local function clean(value)
 if type(value)=='function' then return '<callback>' elseif type(value)=='table' then local out={};for key,item in pairs(value)do out[key]=clean(item)end;return out end;return value
end
local function record(label,fn)local ok,value=pcall(fn);rows[#rows+1]={label,ok,clean(value),vim.v.errmsg};vim.v.errmsg=''end
local function reset()vim.api.nvim_clear_autocmds({group=group});vim.o.eventignore='';vim.g.execution_trace={};vim.g.execution_nested=0 end
local function trace(label,args)local out=vim.g.execution_trace;out[#out+1]={label,args and {args.id,args.event,args.file,args.match,args.buf,args.group,args.data}or{}};vim.g.execution_trace=out end
vim.cmd([=[function! ExecutionFn(...)
let g:execution_trace += [['vimscript', expand('<amatch>'), expand('<afile>'), str2nr(expand('<abuf>'))]]
return v:true
endfunction]=])
for _,event in ipairs({'User','BufEnter','FileType'})do for _,scenario in ipairs({'normal','once','return-true','return-false','return-number','return-string','return-table','add-many','delete-next','delete-self','clear-group','nested-once'})do
 record(event..' '..scenario,function()
  reset();local first,second
  first=vim.api.nvim_create_autocmd(event,{group=group,pattern='*',once=scenario=='once'or scenario=='nested-once',nested=scenario=='nested-once',callback=function(args)
   trace('first',args)
   if scenario=='add-many' then for _=1,64 do vim.api.nvim_create_autocmd(event,{group=group,pattern='*',command='let g:execution_nested += 1'})end
   elseif scenario=='delete-next' then pcall(vim.api.nvim_del_autocmd,second)
   elseif scenario=='delete-self' then pcall(vim.api.nvim_del_autocmd,first)
   elseif scenario=='clear-group' then vim.api.nvim_clear_autocmds({group=group})
   elseif scenario=='nested-once' then vim.api.nvim_exec_autocmds(event,{group=group,pattern='nested',data={nested=true}})
   elseif scenario=='return-true' then return true
   elseif scenario=='return-false' then return false
   elseif scenario=='return-number' then return 0
   elseif scenario=='return-string' then return 'remove'
   elseif scenario=='return-table' then return {} end
  end})
  second=vim.api.nvim_create_autocmd(event,{group=group,pattern='*',callback='ExecutionFn'})
  vim.api.nvim_create_autocmd(event,{group=group,pattern='*',command='let g:execution_nested += 1'})
  vim.api.nvim_exec_autocmds(event,{group=group,pattern='目录/file.c',data={kind='payload',items={1,false,'目录'}}})
  local first_run=vim.deepcopy(vim.g.execution_trace);local first_count=vim.g.execution_nested;local remaining=vim.api.nvim_get_autocmds({group=group})
  if scenario~='add-many' then vim.api.nvim_exec_autocmds(event,{group=group,pattern='again'})end
  return {first_run,first_count,remaining,vim.g.execution_trace,vim.g.execution_nested,vim.api.nvim_get_autocmds({group=group})}
 end)
end end
for _,pattern in ipairs({'*.c','*.h','目录/*.c','*','<buffer>'})do for _,name in ipairs({'fixture.c','directory/file.c','fixture.h','目录/file.c','no.txt'})do
 record('match '..pattern..' '..name,function()
  reset();vim.api.nvim_create_autocmd('BufEnter',{group=group,pattern=pattern,command='let g:execution_nested += 1'})
  local event=ffi.C.event_name2nr('BufEnter',ffi.new('char*[1]'));local text=ffi.new('char[?]',#name+1,name)
  return {ffi.C.has_autocmd(event,text,nil),ffi.C.has_autocmd(event,text,ffi.C.curbuf)}
 end)
end end
for _,verbose in ipairs({0,8,9})do record('verbose '..verbose,function()
 reset();vim.o.verbose=verbose;vim.api.nvim_create_autocmd('User',{group=group,pattern='*',callback='ExecutionFn'});local output=vim.fn.execute('doautocmd execution-production User fixture');vim.o.verbose=0;return {output,vim.g.execution_trace}
end)end
record('partial callback',function()reset();local output=vim.fn.execute("call nvim_create_autocmd('User', {'group': 'execution-production', 'pattern': '*', 'callback': function('ExecutionFn', ['bound'])})");vim.api.nvim_exec_autocmds('User',{pattern='partial'});return {output,vim.g.execution_trace}end)
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
