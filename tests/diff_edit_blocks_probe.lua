-- External diff mode exposes the adjusted list before a full recomputation.
local api, rows = vim.api, {}
local wins,bufs={},{}
for slot=1,3 do
  if slot>1 then vim.cmd.vnew() end
  wins[slot]=api.nvim_get_current_win()
  bufs[slot]=api.nvim_get_current_buf()
  vim.cmd.diffthis()
end
local function snap(label)
  local state={}
  for i,win in ipairs(wins) do
    state[i]=api.nvim_win_call(win,function()
      local lines={}
      for j=1,api.nvim_buf_line_count(0)+1 do
        lines[j]={vim.fn.diff_filler(j),vim.fn.synIDattr(vim.fn.diff_hlID(j,1),'name')}
      end
      return lines
    end)
  end
  rows[#rows+1]={label,state}
end
local edits={
  {0,0,{'prefix'}},{1,3,{}},{3,3,{'new','block'}},{8,10,{}},
  {1,8,{}},{2,3,{'common','left','tail'}},{0,2,{'top'}},
  {0,-1,{'one','line'}},{1,1,{'middle','two'}},
}
for _,flags in ipairs({'filler','internal,filler','internal,filler,linematch:45'}) do
  vim.o.diffopt=flags
  for slot=1,3 do
    local lines={'head','common','left','three','same','right','six','same','eight','end'}
    if slot==2 then lines[3]='other'; lines[6]='new'; lines[9]='other' end
    if slot==3 then table.remove(lines,4);table.insert(lines,8,'add') end
    api.nvim_buf_set_lines(bufs[slot],0,-1,false,lines)
  end
  vim.cmd.diffupdate()
  snap(flags)
  for index,e in ipairs(edits) do
    local buf=bufs[1+index%3]
    local n=api.nvim_buf_line_count(buf)
    api.nvim_buf_set_lines(buf,math.min(e[1],n),math.min(e[2],n),false,e[3])
    snap(flags..index)
  end
  vim.cmd.diffupdate()
  snap(flags..' recomputed')
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
