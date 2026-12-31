local ffi=require('ffi')
ffi.cdef[[void block_autocmds(void);void unblock_autocmds(void);bool is_autocmd_blocked(void);bool trigger_cursorhold(void);int event_name2nr(const char*,char**);bool has_event(int);char *au_event_disable(char*);void au_event_restore(char*);typedef struct {char*data;size_t size;}DispatchString;void do_termresponse_autocmd(DispatchString);]]
local rows={};local group=vim.api.nvim_create_augroup('dispatch-production',{clear=true})
local function record(label,fn)local ok,result=pcall(fn);rows[#rows+1]={label,ok,result,vim.v.errmsg};vim.v.errmsg=''end
local function reset()vim.api.nvim_clear_autocmds({group=group});vim.o.eventignore='';vim.g.dispatch_trace={}end
local function add(event,once,nested)
 vim.api.nvim_create_autocmd(event,{group=group,pattern='*',once=once,nested=nested,callback=function(args)local t=vim.g.dispatch_trace;t[#t+1]={args.event,args.match,args.buf};vim.g.dispatch_trace=t end})
end
for _,event in ipairs({'User','BufEnter','CursorHold','CursorHoldI','TermResponse'})do for _,once in ipairs({false,true})do
 record('gate '..event..' '..tostring(once),function()
  reset();add(event,once,false);local id=ffi.C.event_name2nr(event,ffi.new('char*[1]'))
  local before=ffi.C.has_event(id);ffi.C.block_autocmds();ffi.C.block_autocmds()
  local blocked=ffi.C.is_autocmd_blocked();vim.api.nvim_exec_autocmds(event,{pattern='fixture'});ffi.C.unblock_autocmds()
  local middle={ffi.C.is_autocmd_blocked(),vim.g.dispatch_trace};ffi.C.unblock_autocmds();vim.api.nvim_exec_autocmds(event,{pattern='fixture'})
  return {before,blocked,middle,ffi.C.is_autocmd_blocked(),vim.g.dispatch_trace,ffi.C.has_event(id),ffi.C.trigger_cursorhold()}
 end)
end end
for _,ignore in ipairs({'','User','BufEnter,User','all'})do for _,what in ipairs({',User',',Syntax','',',CursorHold'})do
 record('ignore '..ignore..' '..what,function()
  reset();vim.o.eventignore=ignore;local old=ffi.C.au_event_disable(ffi.new('char[?]',#what+1,what));local saved=ffi.string(old);local changed=vim.o.eventignore;ffi.C.au_event_restore(old);ffi.C.au_event_restore(nil);return {saved,changed,vim.o.eventignore}
 end)
end end
for _,arg in ipairs({'User fixture','User,BufEnter fixture','dispatch-production User fixture','* fixture','Unknown fixture','User | let g:dispatch_next=7','User "comment','User','User,BufEnter,User 目录'})do for _,once in ipairs({false,true})do
 record('do '..arg..' '..tostring(once),function()reset();add('User',once,false);add('BufEnter',false,true);vim.g.dispatch_next=0;local ok,msg=pcall(vim.fn.execute,'doautocmd '..arg);return {ok,msg,vim.g.dispatch_trace,vim.g.dispatch_next,vim.api.nvim_get_autocmds({group=group})}end)
end end
for _,depth in ipairs({0,1,2,3})do record('termresponse '..depth,function()
 reset();add('TermResponse',false,true);for _=1,depth do ffi.C.block_autocmds()end
 local sequence='response-目录';local text=ffi.new('char[?]',#sequence+1,sequence);ffi.C.do_termresponse_autocmd(ffi.new('DispatchString',{text,#sequence}));local during=vim.g.dispatch_trace
 for _=1,depth do ffi.C.unblock_autocmds()end;return {during,vim.g.dispatch_trace,ffi.C.is_autocmd_blocked()}
end)end
local function clean(value)
 if type(value)=='function' then return '<callback>' elseif type(value)=='table' then local out={};for key,item in pairs(value)do out[key]=clean(item)end;return out end;return value
end
rows=clean(rows)
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
