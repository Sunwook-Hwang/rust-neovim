local ffi=require('ffi')
ffi.cdef[[int find_option(const char*);void *get_option(int);void *get_varp_from(void*,void*,void*);void *get_varp_scope_from(void*,int,void*,void*);extern void *curbuf;extern void *curwin;]]
for state=0,1 do
 if state==1 then
  vim.cmd('new')
  vim.bo.undolevels=123;vim.bo.tabstop=3;vim.bo.shiftwidth=2;vim.wo.scrolloff=7
 end
 for _,name in ipairs({'undolevels','tabstop','shiftwidth','scrolloff','lines','columns'}) do
  local index=ffi.C.find_option(name);assert(index>=0)
  local option=ffi.C.get_option(index);local buf,win=ffi.C.curbuf,ffi.C.curwin
  for flag=-1,2 do
   local function call()
    if flag==-1 then return ffi.C.get_varp_from(option,buf,win) end
    return ffi.C.get_varp_scope_from(option,flag,buf,win)
   end
   local pointer=call();assert(pointer~=nil)
   local value=tonumber(ffi.cast('int64_t*',pointer)[0])
   if flag<=0 then assert(value==vim.api.nvim_get_option_value(name,{}),name..' effective') end
   local count=10;local elapsed;local last
   repeat
    local start=vim.uv.hrtime()
    for _=1,count do last=call() end
    elapsed=vim.uv.hrtime()-start
    if elapsed<2000000 then count=count*2 else break end
   until false
   assert(last==pointer)
   io.stdout:write(vim.json.encode({name=name,state=state,flag=flag,value=value,ns=elapsed/count})..'\n')
  end
 end
end
