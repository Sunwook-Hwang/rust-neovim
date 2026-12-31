-- Actual exported production functions, including common LuaJIT FFI and allocator costs.
local ffi=require('ffi');ffi.cdef[[
 void replace_push_nul(void);void replace_join(int);void replace_push(char *,size_t);
 void set_last_insert(int);typedef struct{char *data;size_t size;} BenchString;BenchString get_last_insert(void);
]]
local C=ffi.C;local rows={};local stack_bytes=0;jit.off(true,true)
for _,size in ipairs({0,32,4096})do
 stack_bytes=stack_bytes+size
 if size>0 then local seed=ffi.new('char[?]',size);ffi.fill(seed,size,65);C.replace_push(seed,size)end
 local count=200000;local start=vim.uv.hrtime();for _=1,count do C.replace_push_nul();C.replace_join(0)end
 rows[#rows+1]={name='replace-push/join',bytes=stack_bytes,added_seed_bytes=size,calls=count,ns=(vim.uv.hrtime()-start)/count}
end
for _,char in ipairs({65,0x1f642})do
 local count=100000;local start=vim.uv.hrtime();for _=1,count do C.set_last_insert(char)end
 local elapsed=vim.uv.hrtime()-start;local s=C.get_last_insert();rows[#rows+1]={name='set-last-insert',character=char,calls=count,ns=elapsed/count,output=vim.fn.str2list(ffi.string(s.data,s.size))}
end
io.write(vim.json.encode(rows));vim.cmd('qa!')
