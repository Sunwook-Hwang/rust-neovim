-- Actual native C adapter and Rust production lookup, including user overrides.
local ffi=require('ffi')
ffi.cdef[[int digraph_get(int,int,bool);]]
local cases={{65,65},{79,69},{89,58},{97,97},{32,65},{35,35},{255,65},{65,255},{256,65},{32,512},{-1,65},{65,-1},{65,66},{66,65}}
for _,users in ipairs({0,1,64,256}) do
 if users==1 then vim.fn.digraph_set('AB','☃') end
 if users>1 then
  for i=0,users-1 do vim.fn.digraph_set(string.char(33+i%90,33+math.floor(i/90)),vim.fn.nr2char(1000+i)) end
 end
 for _,case in ipairs(cases) do
  for _,meta in ipairs({false,true}) do
   local expected=ffi.C.digraph_get(case[1],case[2],meta)
   local count=10;local elapsed;local result
   repeat
    local start=vim.uv.hrtime()
    for _=1,count do result=ffi.C.digraph_get(case[1],case[2],meta) end
    elapsed=vim.uv.hrtime()-start
    if elapsed<2000000 then count=count*2 else break end
   until false
   assert(result==expected)
   io.stdout:write(vim.json.encode({users=users,first=case[1],second=case[2],meta=meta,value=result,ns=elapsed/count})..'\n')
  end
 end
end
