local ffi=require('ffi');ffi.cdef[[double api_error_focus_bench(int,int,int,int,uint64_t*);]]
local lib=ffi.load(vim.env.API_ERROR_LIB);local rows={};local loops=2000
for mode=0,5 do for variant=0,1 do for _,size in ipairs({0,1,8,16,128,4096})do
 local samples={};local checksum=ffi.new('uint64_t[1]');local expected
 for k=1,7 do samples[k]=lib.api_error_focus_bench(mode,size,variant,loops,checksum);expected=expected or tostring(checksum[0]);assert(expected==tostring(checksum[0]))end
 rows[#rows+1]={condition=mode..'/'..variant..'/'..size,ns=samples,checksum=expected}
end end end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode({loops=loops,samples=7,rows=rows}));f:close();vim.cmd('qa!')
