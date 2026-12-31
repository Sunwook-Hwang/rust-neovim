local ffi=require('ffi');ffi.cdef[[double api_final_direct_bench(int,int,int,int,uint64_t*);]]
local lib=ffi.load(vim.env.API_DIRECT_LIB);local rows={};local loops=10000
for mode=0,5 do for variant=0,(mode==0 and 2 or mode==3 and 3 or 1)do for _,n in ipairs(mode==3 and {1} or mode>=2 and {0,1,8,16,128,4096} or {0,1,8,16,17,128})do
 if not(mode==1 and variant==1 and n==0)then
 local samples={};local checksum=ffi.new('uint64_t[1]');local expected
 for k=1,7 do samples[k]=lib.api_final_direct_bench(mode,n,variant,loops,checksum);local value=tostring(checksum[0]);expected=expected or value;assert(expected==value)end
 rows[#rows+1]={condition=mode..'/'..variant..'/'..n,ns=samples,checksum=expected}
 end
end end end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode({loops=loops,samples=7,rows=rows}));f:close();vim.cmd('qa!')
