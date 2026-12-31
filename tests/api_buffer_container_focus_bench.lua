-- Actual production parents and a C-loop converter. Inclusive services, not exclusive CPU.
vim.o.swapfile=false
-- Bound undo history and explicitly close each timed edit block with production u_sync.
vim.o.undolevels=1
local ffi=require('ffi')
ffi.cdef[[double api_container_focus_bench(char*,int,uint64_t*);void u_sync(bool);]]
local lib=ffi.load(vim.env.API_CONTAINER_LIB)
local rows={};local samples=7;local loops=tonumber(vim.env.API_FOCUS_LOOPS or '1000')
local function bench(name,fn)
 local expected=fn();local times={}
 for k=1,samples do local sum=0;local t=vim.uv.hrtime();for i=1,loops do sum=sum+fn()end;times[k]=(vim.uv.hrtime()-t)/loops;assert(sum==expected*loops,name)end
 rows[#rows+1]={condition=name,ns=times,checksum=tostring(expected)}
end
if vim.env.API_FOCUS_ONLY~='container' then
for _,n in ipairs({1,16,128})do for _,size in ipairs({8,32,4096,4097,16384})do for _,kind in ipairs({'ascii','nul','dense-nul','unicode'})do
 local text=kind=='ascii' and string.rep('a',size) or kind=='nul' and string.rep('a',size-1)..'\000' or kind=='dense-nul' and string.rep('\000',size) or string.rep('한🙂é',math.max(1,math.floor(size/10)))
 local lines={};for i=1,n do lines[i]=text end;vim.api.nvim_buf_set_lines(0,0,-1,true,lines)
 bench('buffer/get/'..kind..'/'..n..'/'..size,function()local result=vim.api.nvim_buf_get_lines(0,0,-1,true);assert(result[1]==text and result[n]==text);return #result+#result[1]end)
 bench('buffer/set/'..kind..'/'..n..'/'..size,function()ffi.C.u_sync(true);vim.api.nvim_buf_set_lines(0,0,-1,true,lines);return vim.api.nvim_buf_line_count(0)end)
end end end
end
for _,kind in ipairs({'list','dict','mixed'})do for _,depth in ipairs({0,1,2,4,8,14,15,16,17,32,128})do
 -- Construct one-child containers with valid Vimscript syntax.
 local expr='7';for i=1,depth do if kind=='dict' or kind=='mixed' and i%2==0 then expr='{"key":'..expr..'}' else expr='['..expr..']'end end
 local expected=vim.api.nvim_eval(expr);vim.api.nvim_set_var('api_focus',expected)
 bench('container/parent/'..kind..'/'..depth,function()local x=vim.api.nvim_get_var('api_focus');local d=0;while type(x)=='table'do x=x.key or x[1];d=d+1 end;assert(x==7 and d==depth);return d+7 end)
 local direct_loops=tonumber(vim.env.API_DIRECT_LOOPS or loops)
 local times={};local checksum=ffi.new('uint64_t[1]');local sum
 for k=1,samples do times[k]=lib.api_container_focus_bench(ffi.cast('char*',expr),direct_loops,checksum);sum=sum or tostring(checksum[0]);assert(sum==tostring(checksum[0]))end
 rows[#rows+1]={condition='container/direct/'..kind..'/'..depth,ns=times,checksum=sum,loops=direct_loops}
end end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode({loops=loops,samples=samples,rows=rows}));f:close();vim.cmd('qa!')
