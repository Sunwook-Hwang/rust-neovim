local ffi=require('ffi')
ffi.cdef[[int digraph_get(int,int,bool);]]
local output=ffi.new('int32_t[?]',256*256*2)
local file=assert(io.open(vim.env.REOVIM_REPORT,'wb'))
for _,state in ipairs({0,1}) do
 if state==1 then
  vim.fn.digraph_set('AB','☃')
  for i=0,255 do vim.fn.digraph_set(string.char(33+i%90,33+math.floor(i/90)),vim.fn.nr2char(1000+i)) end
 end
 local at=0
 for first=0,255 do for second=0,255 do
  for _,meta in ipairs({false,true}) do output[at]=ffi.C.digraph_get(first,second,meta);at=at+1 end
 end end
 file:write(ffi.string(output,ffi.sizeof(output)))
end
file:close();vim.cmd('qa!')
