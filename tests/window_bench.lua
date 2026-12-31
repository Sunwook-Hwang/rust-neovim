local repeats=tonumber(os.getenv('REOVIM_REPEATS'))or 1
local selected=os.getenv('REOVIM_WORKLOAD')
local result={}
vim.o.lines=60;vim.o.columns=180;vim.o.winminheight=1;vim.o.winminwidth=1
vim.cmd('vsplit | split | wincmd l | vsplit | split | wincmd l | vsplit | split')
local wins=vim.api.nvim_tabpage_list_wins(0)
local function measure(name,fn)
 if selected and selected~=name then return end
 local start=vim.uv.hrtime()
 for _=1,repeats do fn()end
 result[name]=(vim.uv.hrtime()-start)/1e6/repeats
end
measure('window_query_ms',function()
 for i=1,6000 do
  local id=wins[i%#wins+1]
  vim.fn.win_id2tabwin(id);vim.fn.win_id2win(id);vim.fn.win_getid(i%#wins+1)
  vim.fn.getwininfo(id)
 end
end)
measure('frame_resize_ms',function()
 for i=1,1200 do
  vim.api.nvim_set_current_win(wins[i%#wins+1])
  vim.cmd('vertical resize '..(20+i%65));vim.cmd('resize '..(5+i%18))
  if i%8==0 then vim.cmd('wincmd =')end
 end
end)
measure('window_context_ms',function()
 for i=1,1500 do vim.fn.win_execute(wins[i%#wins+1],'silent let w:bench_context = 1')end
end)
measure('window_switch_ms',function()
 for i=1,5000 do
  local target=wins[i%#wins+1]
  vim.api.nvim_set_current_win(target)
  assert(vim.api.nvim_get_current_win()==target)
 end
end)
assert(#wins>=4)
for _,win in ipairs(wins)do
 assert(#vim.fn.getwininfo(win)==1)
 if result.window_context_ms then assert(vim.api.nvim_win_get_var(win,'bench_context')==1)end
end
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(result));f:close()
vim.cmd('qa!')
