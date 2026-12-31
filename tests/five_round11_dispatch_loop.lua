
local ffi=require('ffi');ffi.cdef[[double round11_dispatch(int,int,int,int,uint64_t*);]];local lib=ffi.load(vim.env.ROUND11_DIR..'/dispatch-loop.dylib');local q=ffi.new('uint64_t[1]');local rows={}
for op=0,1 do for _,n in ipairs(op==0 and {0,1}or{1,8,32})do local times={C={},Rust={}};local expected;for i=1,5 do for _,k in ipairs(i%2==1 and {0,1}or{1,0})do local ns=lib.round11_dispatch(k,op,op==0 and 100000 or 2000,n,q);local check=tostring(q[0]);expected=expected or check;assert(check==expected);table.insert(times[k==0 and'C'or'Rust'],ns)end end;table.insert(rows,{condition='dispatch/'..op..'/'..n,ns=times,checksum=expected})end end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
