local ffi = require('ffi')
ffi.cdef[[extern void *curbuf; char *prompt_get_input(void *); void xfree(void *);]]
local offsets = vim.json.decode(assert(os.getenv('REOVIM_PROMPT_OFFSETS')))
vim.bo.buftype = 'prompt'
local report = {}
for _, count in ipairs({1,8,64,256,1024}) do
  local lines = {}
  for i = 1,count do lines[i] = ('abc한🙂%04d'):format(i) end
  vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
  local buffer = ffi.cast('uint8_t *',ffi.C.curbuf)
  local first = ffi.cast('int32_t *',buffer+offsets[1])
  local column = ffi.cast('int32_t *',buffer+offsets[2])
  local oldfirst,oldcolumn = first[0],column[0]
  first[0],column[0] = 1,3
  local expected = table.concat(lines,'\n'):sub(4)
  local result = ffi.C.prompt_get_input(buffer)
  assert(ffi.string(result)==expected)
  ffi.C.xfree(result)
  local rounds = math.max(100,math.floor(8000/count))
  local checksum=0
  local start=vim.uv.hrtime()
  for _=1,rounds do
    result=ffi.C.prompt_get_input(buffer)
    checksum=checksum+tonumber(ffi.cast('uint8_t *',result)[0])
    ffi.C.xfree(result)
  end
  local elapsed=vim.uv.hrtime()-start
  assert(checksum==expected:byte(1)*rounds)
  first[0],column[0]=oldfirst,oldcolumn
  report[#report+1]={lines=count,rounds=rounds,bytes=#expected,ns=elapsed/rounds}
end
local output=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'))
output:write(vim.json.encode(report));output:close()
vim.cmd('qa!')
