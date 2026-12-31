-- Function timing only: production entry points, no editor/E2E workload.
local ffi=require('ffi')
local rust=os.getenv('REOVIM_FUNCTION_MODE')=='rust'
local prefix=rust and 'reovim_' or ''
ffi.cdef('uint64_t '..prefix..'profile_divide(uint64_t,int); uint64_t '..prefix..'profile_add(uint64_t,uint64_t); uint64_t '..prefix..'profile_sub(uint64_t,uint64_t); uint64_t '..prefix..'profile_self(uint64_t,uint64_t,uint64_t); int '..prefix..'profile_cmp(uint64_t,uint64_t);')
local divide=ffi.C[prefix..'profile_divide'];local add=ffi.C[prefix..'profile_add'];local sub=ffi.C[prefix..'profile_sub'];local own=ffi.C[prefix..'profile_self'];local cmp=ffi.C[prefix..'profile_cmp']
local rows={}
local function bench(name,count,fn)
 for i=1,1000 do fn(i)end
 local samples={};local checksum
 for trial=1,7 do local start=vim.uv.hrtime();for i=1,count do checksum=fn(i)end;samples[#samples+1]=(vim.uv.hrtime()-start)/count end
 table.sort(samples);rows[#rows+1]={name=name,ns=samples[4],samples_ns=samples,checksum=tostring(checksum),iterations=count}
end
bench('profile_divide',300000,function(i)return divide(i,3)end)
bench('profile_add',300000,function(i)return add(i,17)end)
bench('profile_sub',300000,function(i)return sub(i,17)end)
bench('profile_self',300000,function(i)return own(i,i+30,20)end)
bench('profile_cmp',300000,function(i)return cmp(i,i+17)end)
vim.api.nvim_buf_set_lines(0,0,-1,false,{string.rep('abc\tde ',20),string.rep('한🙂x ',20),'third line'})
local number=vim.fn.bufnr('%');local first={number,1,2,0};local last={number,2,20,0}
for _,kind in ipairs({'v','V','\22'..'7'})do local opts={type=kind,exclusive=true};bench('getregion:'..kind,10000,function()return #vim.fn.getregion(first,last,opts)end);bench('getregionpos:'..kind,10000,function()return #vim.fn.getregionpos(first,last,opts)end)end
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
