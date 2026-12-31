-- Existing literal kernels, measured separately from compilation and buffer creation.
local lines={}
for i=1,50000 do lines[i]=('prefix_%d SeArCh_TaRgEt 한글🙂 éÉ suffix'):format(i) end
vim.o.swapfile=false
vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
local cases={
  {name='ascii_sensitive',pattern='SeArCh_TaRgEt'},
  {name='ascii_ignorecase',pattern='\\csearch_target'},
  {name='unicode_sensitive',pattern='한글🙂 éÉ'},
  {name='unicode_ignorecase',pattern='\\c한글🙂 Éé'},
}
local report={}
for _,case in ipairs(cases) do
  local t=vim.uv.hrtime()
  for _=1,40 do
    local result=vim.fn.searchcount({pattern=case.pattern,maxcount=0,timeout=0})
    assert(result.total==#lines,case.name..':'..result.total)
  end
  report[case.name]=(vim.uv.hrtime()-t)/1e6
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
