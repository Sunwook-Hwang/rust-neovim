-- Stateful recognition, random cache restore and edit invalidation workloads.
local times, checksum = {}, 0
local lines = {}
for i=1,512 do
  lines[i] = ({'BEGIN TODO child {', 'child é 한글🙂 value value value', 'nested child } END', 'keyword TODO next child'})[(i-1)%4+1]
end
local function setup(engine)
  vim.o.regexpengine=engine
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
  vim.cmd([[
syntax clear
syntax keyword RKeyword TODO keyword
syntax keyword RChild child contained
syntax region ROuter start=/BEGIN/ end=/END/ contains=RInner,RChild,RKeyword
syntax region RInner start=/{/ end=/}/ contains=RChild keepend
syntax match RWord /value\+/ containedin=ALL
syntax sync minlines=12 maxlines=24
]])
end
local function query(row,col)
  local id=vim.fn.synID(row,col,1)
  local name=vim.fn.synIDattr(id,'name')
  checksum=checksum+#name
end
local function timed(name,fn)
  local start=vim.uv.hrtime();fn();times[name]=(vim.uv.hrtime()-start)/1e6
end
for _,engine in ipairs({1,2}) do
  setup(engine)
  timed('random_state_engine'..engine..'_ms',function()
    for i=1,6000 do local row=1+(i*47)%512;query(row,1+(i*19)%#lines[row]) end
  end)
  timed('edit_invalidation_engine'..engine..'_ms',function()
    for i=1,300 do local row=1+(i*43)%512;vim.fn.setline(row,i%2==0 and lines[row] or 'BEGIN child { TODO');query(row,8);query(math.min(row+3,512),4) end
  end)
end
vim.fn.writefile({vim.json.encode({timings=times,checksum=checksum})},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
