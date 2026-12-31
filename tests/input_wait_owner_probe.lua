-- Bounded input diagnostics, undo synchronization, GC and shared profiling storage.
jit.off()
local ffi=require('ffi')
ffi.cdef[[void openscript(char *,bool);void u_sync(bool);void prof_input_start(void);void prof_input_end(void);uint64_t profile_get_wait(void);void profile_set_wait(uint64_t);]]
local rows={}
local function record(label,fn)local ok,value=pcall(fn);rows[#rows+1]={label,ok,ok and value or tostring(value)}end
record('script_open_error',function()
 _G.wait_owner_call=function()local path='build/abi/input-wait-owner/missing-input-script';ffi.C.openscript(ffi.new('char[?]',#path+1,path),false)end
 return vim.fn.execute('lua wait_owner_call()')
end)
_G.wait_owner_call=nil
for _,options in ipairs({{number=true},{number=false},{cursor='bad'},{cursor='한🙂'},{cursor={}}})do
 record('getcharstr_options',function()return vim.fn.getcharstr(0,options)end)
end
record('undo_sync',function()
 vim.api.nvim_buf_set_lines(0,0,-1,true,{'before'});ffi.C.u_sync(true)
 vim.api.nvim_buf_set_lines(0,0,-1,true,{'after'});ffi.C.u_sync(false)
 local tree=vim.fn.undotree();return{vim.api.nvim_buf_get_lines(0,0,-1,true),tree.synced,tree.seq_cur,tree.seq_last}
end)
record('garbage_collect',function()vim.fn.garbagecollect(1);return true end)
record('profile_pair',function()
 local saved=ffi.C.profile_get_wait();ffi.C.profile_set_wait(ffi.new('uint64_t',1234567))
 local before=ffi.C.profile_get_wait();ffi.C.prof_input_start();ffi.C.prof_input_end();local after=ffi.C.profile_get_wait()
 ffi.C.profile_set_wait(saved);return{before==1234567,after>=before,ffi.C.profile_get_wait()==saved}
end)
io.stdout:write(vim.json.encode(rows))
