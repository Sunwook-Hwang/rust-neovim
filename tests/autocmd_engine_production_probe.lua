local ffi=require('ffi')
ffi.cdef[[int event_name2nr(const char*,char**);void *buflist_findnr(int);bool apply_autocmds_group(int,char*,char*,bool,int,void*,void*,void*);int autocmd_no_enter;int autocmd_no_leave;int RedrawingDisabled;bool KeyTyped;bool is_autocmd_blocked(void);void block_autocmds(void);void unblock_autocmds(void);]]
local rows={};local group=vim.api.nvim_create_augroup('engine-production',{clear=true})
local function clean(value)if type(value)=='function'then return '<callback>'elseif type(value)=='table'then local out={};for key,item in pairs(value)do out[key]=clean(item)end;return out end;return value end
local function record(label,fn)local ok,result=pcall(fn);rows[#rows+1]={label,ok,clean(result),vim.v.errmsg};vim.v.errmsg=''end
local function reset()vim.api.nvim_clear_autocmds({group=group});vim.o.eventignore='';vim.wo.eventignorewin='';vim.g.engine_trace={};vim.g.engine_count=0;vim.bo.modified=false;vim.fn.setreg('/','saved-pattern');ffi.C.autocmd_no_enter=0;ffi.C.autocmd_no_leave=0 end
local function snapshot()return {vim.g.engine_trace,vim.g.engine_count,vim.bo.modified,vim.fn.getreg('/'),tonumber(ffi.C.RedrawingDisabled),ffi.C.KeyTyped,ffi.C.is_autocmd_blocked(),vim.fn.did_filetype(),vim.api.nvim_get_current_buf()}end
local function apply(event,name,force,buf)
 local id=ffi.C.event_name2nr(event,ffi.new('char*[1]'));local text=name and ffi.new('char[?]',#name+1,name)or nil;return ffi.C.apply_autocmds_group(id,text,nil,force,group,buf and ffi.C.buflist_findnr(buf)or nil,nil,nil)
end
local events={'User','BufReadPost','BufWritePost','FileAppendPost','VimLeave','VimLeavePre','FileType','Syntax','FileChangedShell','FileChangedShellPost','ColorScheme','OptionSet','ModeChanged','MarkSet','CursorMoved','BufEnter','WinEnter','BufLeave','WinLeave'}
for _,event in ipairs(events)do for _,mode in ipairs({'normal','ignored','blocked','noenter','noleave','nested'})do
 record(event..' '..mode,function()
  reset();vim.api.nvim_create_autocmd(event,{group=group,pattern='*',nested=mode=='nested',callback=function(args)
   local trace=vim.g.engine_trace;trace[#trace+1]={args.event,args.file,args.match,args.buf,vim.fn.did_filetype()};vim.g.engine_trace=trace
   vim.g.engine_count=vim.g.engine_count+1;vim.bo.modified=true;vim.fn.setreg('/','changed-pattern');ffi.C.KeyTyped=not ffi.C.KeyTyped
   if mode=='nested'and vim.g.engine_count==1 then apply(event,'inner',false,vim.api.nvim_get_current_buf())end
  end})
  if mode=='ignored'then vim.o.eventignore=event elseif mode=='blocked'then ffi.C.block_autocmds()elseif mode=='noenter'then ffi.C.autocmd_no_enter=1 elseif mode=='noleave'then ffi.C.autocmd_no_leave=1 end
  local before=snapshot();local did=apply(event,'目录/file.c',false,vim.api.nvim_get_current_buf());local after=snapshot()
  if mode=='blocked'then ffi.C.unblock_autocmds()end;ffi.C.autocmd_no_enter=0;ffi.C.autocmd_no_leave=0;vim.o.eventignore='';return {before,did,after,snapshot()}
 end)
end end
for _,name in ipairs({false,'','|','"comment','relative/file.c','目录/file.c',string.rep('a',1023),string.rep('a',1024),string.rep('a',1025),string.rep('a',5000)})do for _,event in ipairs({'User','FileType','Syntax','BufReadPost'})do
 record('filename '..event..' '..tostring(name),function()
  reset();vim.api.nvim_create_autocmd(event,{group=group,pattern='*',callback=function(args)local t=vim.g.engine_trace;t[#t+1]={args.file,args.match,args.buf};vim.g.engine_trace=t end});return {apply(event,name or nil,true,vim.api.nvim_get_current_buf()),snapshot()}
 end)
end end
record('nesting limit',function()
 reset();vim.api.nvim_create_autocmd('User',{group=group,pattern='*',nested=true,callback=function()vim.g.engine_count=vim.g.engine_count+1;if vim.g.engine_count<20 then apply('User','nested',false,vim.api.nvim_get_current_buf())end end});local did=apply('User','outer',false,vim.api.nvim_get_current_buf());return {did,snapshot()}
end)
record('error restore',function()
 reset();vim.api.nvim_create_autocmd('User',{group=group,pattern='*',callback=function()error('engine contract error')end});local did=apply('User','error',true,vim.api.nvim_get_current_buf());return {did,snapshot()}
end)
record('buffer switch',function()
 reset();local first=vim.api.nvim_get_current_buf();local nextbuf=vim.api.nvim_create_buf(true,false);vim.api.nvim_create_autocmd('User',{group=group,pattern='*',callback=function()vim.api.nvim_set_current_buf(nextbuf)end});local did=apply('User','switch',true,first);local after=snapshot();vim.api.nvim_set_current_buf(first);vim.api.nvim_buf_delete(nextbuf,{force=true});return {did,after,snapshot()}
end)
record('blocked wipe removes local patterns',function()
 reset();local buffer=vim.api.nvim_get_current_buf();vim.api.nvim_create_autocmd('User',{group=group,buffer=buffer,command='let g:engine_count += 1'});ffi.C.block_autocmds();local did=apply('BufWipeout',nil,false,buffer);ffi.C.unblock_autocmds();return {did,vim.api.nvim_get_autocmds({group=group}),snapshot()}
end)
record('window ignore',function()
 reset();vim.api.nvim_create_autocmd('BufEnter',{group=group,pattern='*',command='let g:engine_count += 1'});vim.wo.eventignorewin='BufEnter';local did=apply('BufEnter','ignored',true,vim.api.nvim_get_current_buf());vim.wo.eventignorewin='';return {did,snapshot()}
end)
record('other tab windows',function()
 reset();local firsttab=vim.api.nvim_get_current_tabpage();local firstbuf=vim.api.nvim_get_current_buf();vim.cmd('tabnew');local tab=vim.api.nvim_get_current_tabpage();local buffer=vim.api.nvim_get_current_buf();vim.wo.eventignorewin='BufEnter';vim.cmd('split');vim.wo.eventignorewin='';vim.api.nvim_set_current_tabpage(firsttab)
 vim.api.nvim_create_autocmd('BufEnter',{group=group,pattern='*',command='let g:engine_count += 1'});local did=apply('BufEnter','other',true,buffer);local after=snapshot();vim.api.nvim_set_current_tabpage(tab);vim.cmd('tabclose!');vim.api.nvim_set_current_buf(firstbuf);return {did,after}
end)
vim.cmd([=[function! EngineCaller()
let local_value = 42
call nvim_exec_autocmds('User', {'pattern':'function'})
return local_value
endfunction]=])
record('function frame/profile',function()
 reset();vim.api.nvim_create_autocmd('User',{group=group,pattern='*',command="let g:engine_count = exists('l:local_value')"});vim.cmd('profile start engine-profile.log');vim.cmd('profile func EngineCaller');local value=vim.fn.EngineCaller();vim.cmd('profile stop');return {value,snapshot()}
end)
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
