local api, rows = vim.api, {}
local ns = api.nvim_create_namespace('diff transfer')
local lines = {
  {'head','left','same','more','here','middle','end','last'},
  {'head','right','same','middle','extra','end','last','tail'},
  {'head','third','same','more','here','middle','end','last'},
}
local function run(n, command, range, flags)
  vim.cmd('silent! tabonly! | only! | enew!')
  vim.o.diffopt = flags
  local buffers = {}
  for i = 1,n do
    if i > 1 then vim.cmd.vnew() end
    local buf = api.nvim_get_current_buf()
    buffers[i] = buf
    api.nvim_buf_set_lines(buf,0,-1,false,lines[i])
    api.nvim_buf_set_extmark(buf,ns,2,0,{})
    api.nvim_buf_set_extmark(buf,ns,6,0,{})
    vim.cmd.diffthis()
  end
  vim.cmd.diffupdate()
  api.nvim_win_set_cursor(0,{2,0})
  local changed = 0
  local event = api.nvim_create_autocmd('DiffUpdated',{callback=function() changed = changed+1 end})
  local ok, err = pcall(vim.cmd, range .. command .. ' ' .. buffers[1])
  local state = {flags, command, range, n, ok, tostring(err):match('E%d+') or '', changed}
  for _, buf in ipairs(buffers) do
    state[#state+1] = {
      api.nvim_buf_get_lines(buf,0,-1,false),
      api.nvim_buf_get_extmarks(buf,ns,0,-1,{}),
    }
  end
  state[#state+1] = api.nvim_win_get_cursor(0)
  rows[#rows+1] = state
  api.nvim_del_autocmd(event)
  vim.cmd('diffoff!')
  for _,buf in ipairs(buffers) do if api.nvim_buf_is_valid(buf) then api.nvim_buf_delete(buf,{force=true}) end end
end
for _, flags in ipairs({'internal,filler','internal,filler,linematch:60'}) do
  for _,command in ipairs({'diffget','diffput'}) do
    for _,range in ipairs({'','1,2','2,5','3,8','%'}) do
      for n=2,3 do run(n,command,range,flags) end
    end
  end
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
