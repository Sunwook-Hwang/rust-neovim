-- Timed production encoder calls only; includes interpreter/call/allocator services.
local rows={}
local rounds=tonumber(os.getenv('REOVIM_ITERATIONS') or '10000')
vim.cmd([[function! RviEncoderBench(Value, Mode, Count)
for i in range(a:Count)
if a:Mode == 0
let result=string(a:Value)
elseif a:Mode == 1
let result=json_encode(a:Value)
else
let result=msgpackdump([a:Value], 'B')
endif
endfor
endfunction]])
local cases={
 {'scalar', '123456789'},
 {'quoted',"repeat('ab''한글',16)"},
 {'list','range(100)'},
 {'nested',"repeat([{'a':[1,2,3],'b':'한글'}],16)"},
 {'blob',"eval('0z'..repeat('FF00ABCD',512))"},
 {'special-string',"{'_TYPE':v:msgpack_types.string,'_VAL':[repeat('abc',100)]}"},
}
for _,case in ipairs(cases)do
 vim.cmd('let g:RviEncoderInput='..case[2])
 for mode=0,2 do
  -- Retrieve value inside Vimscript to preserve special-list identity.
  vim.cmd('call RviEncoderBench(g:RviEncoderInput,'..mode..',100)')
  local start=vim.uv.hrtime()
  vim.cmd('call RviEncoderBench(g:RviEncoderInput,'..mode..','..rounds..')')
  rows[#rows+1]={name=case[1],mode=mode,ns=(vim.uv.hrtime()-start)/rounds}
 end
end
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
