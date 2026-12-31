-- Actual callback_call owner, including Vimscript/Lua dispatch services.
local ffi=require('ffi');jit.off(true,true)
ffi.cdef[[
typedef union {int64_t number;double floating;void *pointer;} FPData;
typedef struct {int kind;int lock;FPData data;} FPValue;
typedef struct {union {char *name;void *partial;int ref;} data;int kind;} FPCallback;
bool callback_call(FPCallback *,int,FPValue *,FPValue *);void tv_clear(FPValue *);
int get_callback_depth(void);
]]
local C=ffi.C;local rows,contracts={},{};local count=tonumber(vim.env.CALLBACK_LOOPS)or 20000
assert(ffi.sizeof('FPCallback')==16 and ffi.sizeof('FPValue')==16)
_G.FPCallbackLua=function()return 17 end
for _,length in ipairs({8,64,512})do
 local name='F'..string.rep('p',length-1)
 vim.cmd('function! '..name..'()\n return 17\nendfunction')
 for _,mode in ipairs({'vim','lua'})do
  local value=mode=='vim'and name or 'v:lua.FPCallbackLua'
  local backing=ffi.new('char[?]',#value+1,value);local cb=ffi.new('FPCallback[1]');cb[0].data.name=backing;cb[0].kind=1
  local args,ret=ffi.new('FPValue[21]'),ffi.new('FPValue[1]')
  local function run()
   assert(C.callback_call(cb,0,args,ret));assert(ret[0].kind==1 and ret[0].data.number==17)
   C.tv_clear(ret);return 17
  end
  for _=1,100 do run()end
  local sum=0;local start=vim.uv.hrtime();for _=1,count do sum=sum+run()end
  rows[#rows+1]={condition=mode..'/'..length,ns=(vim.uv.hrtime()-start)/count,checksum=sum}
  contracts[#contracts+1]={mode,length,sum,C.get_callback_depth()}
 end
 vim.cmd('delfunction '..name)
end
-- The empty callback must not touch argv or ret, or unbalance callback depth.
local cb=ffi.new('FPCallback[1]');local a=ffi.new('FPValue[1]');local ret=ffi.new('FPValue[1]')
contracts[#contracts+1]={'none',C.callback_call(cb,0,a,ret),C.get_callback_depth()}
-- Exercise callbacks from production autocmd and queued Lua dispatch separately.
local events={};local group=vim.api.nvim_create_augroup('FPCallbackEvents',{clear=true})
vim.api.nvim_create_autocmd('User',{group=group,pattern='FPCallback',callback=function()
 events[#events+1]='outer';vim.schedule(function()events[#events+1]='scheduled'end)
 vim.api.nvim_exec_autocmds('User',{pattern='FPInner'})
end})
vim.api.nvim_create_autocmd('User',{group=group,pattern='FPInner',callback=function()events[#events+1]='inner'end})
vim.api.nvim_exec_autocmds('User',{pattern='FPCallback'});assert(vim.wait(1000,function()return #events==3 end,1))
contracts[#contracts+1]=events
vim.fn.writefile({vim.json.encode({rows=rows,contracts=contracts})},assert(vim.env.REOVIM_REPORT));vim.cmd('qa!')
