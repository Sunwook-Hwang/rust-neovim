-- Inclusive production function timing: LuaJIT FFI and Native services remain in the path.
local ffi=require('ffi')
ffi.cdef[[int oneleft(void);int oneright(void);int ins_copychar(int);]]
local b=vim.api.nvim_create_buf(false,true)
vim.api.nvim_set_current_buf(b)
vim.wo.virtualedit=''
vim.wo.foldenable=false
vim.wo.wrap=false
local cases={}
for _,value in ipairs({{'ascii','abcdefghijklmnopqrstuvwxyz'},{'unicode','🙂界éabcdef🙂界'}})do
 vim.api.nvim_buf_set_lines(b,0,-1,true,{value[2],value[2]})
 for _,operation in ipairs({'left_right','copy'})do
  vim.api.nvim_win_set_cursor(0,{1,0})
  local function run(n)
   local sum=0
   for _=1,n do
    if operation=='copy' then sum=sum+ffi.C.ins_copychar(2)
    else sum=sum+ffi.C.oneright()+ffi.C.oneleft() end
   end
   return sum
  end
  run(1000)
  local iterations=100000
  local start=vim.uv.hrtime();local sum=run(iterations);local elapsed=vim.uv.hrtime()-start
  cases[#cases+1]={condition=value[1]..':'..operation,iterations=iterations,checksum=sum,ns=elapsed/iterations}
 end
end
io.write(vim.json.encode(cases))
