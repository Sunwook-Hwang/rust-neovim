local ffi=require('ffi')
ffi.cdef[[void reovim_trigger_ui(uint64_t,bool);void reovim_trigger_focus(bool);void reovim_trigger_suspend(bool);bool reovim_trigger_filetype(bool);int reovim_trigger_secure(int);bool reovim_trigger_did_filetype(void);]]
local lib=ffi.load(os.getenv('REOVIM_TRIGGER_LIBRARY'))
local function ui(id,attached)lib.reovim_trigger_ui(id,attached)end
local function focus(gained)lib.reovim_trigger_focus(gained)end
local function suspend(value)lib.reovim_trigger_suspend(value)end
local function filetype(force)return lib.reovim_trigger_filetype(force)end
jit.off(ui,true);jit.off(focus,true);jit.off(suspend,true);jit.off(filetype,true)
local rows,trace={},{}
local group=vim.api.nvim_create_augroup('trigger-fixture',{clear=true})
local function snapshot()return {vim.api.nvim_get_current_buf(),lib.reovim_trigger_secure(-1),lib.reovim_trigger_did_filetype(),vim.deepcopy(vim.v.event)}end
local function reset()vim.api.nvim_clear_autocmds({group=group});trace={};vim.v.errmsg=''end
local function record(name,fn)local before=snapshot();local ok,res=pcall(fn);rows[#rows+1]={name,before,ok,res or false,vim.deepcopy(trace),snapshot(),vim.v.errmsg}end
for _,attached in ipairs({true,false})do for _,id in ipairs({0,1,2^32,2^40})do
 reset();vim.api.nvim_create_autocmd({'UIEnter','UILeave'},{group=group,callback=function(args)
  local value=vim.deepcopy(vim.v.event);local ok,e=pcall(vim.cmd,'let v:event.chan = 9');trace[#trace+1]={args.event,value,ok,tostring(e),snapshot()};ui(999,not attached)
 end});record('ui '..tostring(attached)..' '..id,function()ui(id,attached)end)
end end
for _,gained in ipairs({false,true})do
 reset();vim.api.nvim_create_autocmd({'FocusGained','FocusLost'},{group=group,callback=function(args)trace[#trace+1]={args.event,snapshot()};focus(not gained)end});record('focus '..tostring(gained),function()focus(gained);focus(gained)end)
end
reset();vim.api.nvim_create_autocmd({'VimSuspend','VimResume'},{group=group,callback=function(args)trace[#trace+1]={args.event,snapshot()};if args.event=='VimSuspend'then suspend(false)end end})
record('resume without suspend',function()suspend(false);return #trace end)
for cycle=1,3 do record('suspend-resume '..cycle,function()suspend(true);suspend(true);suspend(false);suspend(false);return vim.wait(1000,function()return #trace>=cycle*2 end,5)end)end
vim.api.nvim_clear_autocmds({group=group});vim.bo.filetype='fixture-ft'
for _,mode in ipairs({'plain','nested-reject','nested-force','error'})do for _,force in ipairs({false,true})do
 reset();local nested=false
 vim.api.nvim_create_autocmd('FileType',{group=group,nested=true,callback=function(args)
  trace[#trace+1]={args.event,args.match,snapshot()}
  if not nested and mode:find('nested',1,true)then nested=true;trace[#trace+1]={'inner',filetype(mode=='nested-force'),snapshot()}end
  if mode=='error'then error('fixture-filetype-error')end
 end})
 record('filetype '..mode..' '..tostring(force),function()local old=lib.reovim_trigger_secure(7);local ret=filetype(force);local after=lib.reovim_trigger_secure(-1);lib.reovim_trigger_secure(old);return {ret,after}end)
end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
