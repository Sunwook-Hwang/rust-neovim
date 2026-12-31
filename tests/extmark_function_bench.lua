-- Actual extmark_get inclusive allocation/lookup; setup and vector release excluded.
local f=assert(io.open('tests/extmark_native_probe.lua'));local s=f:read('*a');f:close()
assert(loadstring(s:sub(1,assert(s:find('local records={}',1,true))-1)))()
local ffi=require('ffi');local rows={};local lines={};for i=1,300 do lines[i]=string.rep('abcdef',20)end
vim.api.nvim_buf_set_lines(0,0,-1,false,lines);local b=ffi.C.curbuf
for _,count in ipairs({64,420})do
 ffi.C.extmark_free_all(b);local decor=ffi.new('InlineDecor');local id=ffi.new('uint32_t[1]')
 for i=1,count do id[0]=i;ffi.C.extmark_set(b,i%2+1,id,i%80,i%19,i%80+5,i%23,decor,i%4==0 and 256 or 0,false,true,false,false,nil)end
 for _,case in ipairs({{'all',4294967295,1,false},{'namespace',1,1,false},{'missing-namespace',99,1,false},{'highlight',4294967295,32,false},{'missing-type',4294967295,2,false},{'overlap-control',1,1,true}})do
  collectgarbage('collect');local elapsed,sum=0,0;local iterations=1000
  for i=1,iterations do
   local start=vim.uv.hrtime();local v=ffi.C.extmark_get(b,case[2],0,0,2000,2000,100000,case[3],case[4]);elapsed=elapsed+tonumber(vim.uv.hrtime()-start)
   sum=sum+tonumber(v.size);ffi.C.free(v.items)
  end
  rows[#rows+1]={case=case[1],count=count,iterations=iterations,ns=elapsed/iterations,checksum=sum}
 end
end
ffi.C.extmark_free_all(b);io.write(vim.json.encode(rows),'\n')
