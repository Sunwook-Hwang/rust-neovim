-- Timings of actual functions; put setup is outside each timed interval.
local ffi=require('ffi');ffi.cdef[[void format_reg_type(int,int,char *,size_t);int ins_typebuf(char *,int,int,bool,bool);int vpeekc(void);void flush_buffers(int);void do_put(int,void *,int,int,int);extern int State;]]
local uv=vim.uv;local out=ffi.new('char[16]');local result={};local iterations=100000;local sum=0
local started=uv.hrtime();for i=1,iterations do ffi.C.format_reg_type(2,1234,out,16);sum=sum+tonumber(out[0]);end
result[#result+1]={condition='format block width 1234',ns=tonumber(uv.hrtime()-started)/iterations,checksum=sum,unit='ns/call including LuaJIT FFI'}
ffi.C.flush_buffers(1);ffi.C.State=1;local bytes=ffi.new('char[2]','z');assert(ffi.C.ins_typebuf(bytes,-1,0,true,false)~=0);sum=0
started=uv.hrtime();for i=1,iterations do sum=sum+ffi.C.vpeekc();end
result[#result+1]={condition='peek noremap mapped byte',ns=tonumber(uv.hrtime()-started)/iterations,checksum=sum,unit='ns/call including LuaJIT FFI and input poll'}
ffi.C.flush_buffers(1)
local b=vim.api.nvim_create_buf(false,true);vim.api.nvim_set_current_buf(b);vim.o.report=100000;vim.wo.virtualedit='';vim.wo.foldenable=false;vim.wo.wrap=false;vim.bo.tabstop=4;vim.bo.autoindent=false
for _,fixture in ipairs({{{'X'},'v',0,'character put'},{{'one','two'},'V',0,'line put'},{{'X','Y'},'\0224',0,'block put'}})do
 vim.fn.setreg('a',fixture[1],fixture[2]);local elapsed=0;sum=0;local count=1000
 for i=1,count do
  vim.api.nvim_buf_set_lines(b,0,-1,true,{'base text','second','last'});vim.api.nvim_win_set_cursor(0,{1,2});ffi.C.State=1
  local start=uv.hrtime();ffi.C.do_put(97,nil,1,1,fixture[3]);elapsed=elapsed+tonumber(uv.hrtime()-start)
  sum=sum+#vim.api.nvim_buf_get_lines(b,0,-1,true)
 end
 result[#result+1]={condition=fixture[4],ns=elapsed/count,checksum=sum,unit='ns/call including LuaJIT FFI, clock interval and child services; API setup excluded'}
end
io.write(vim.json.encode(result),'\n')
