-- Untimed actual function parents. No terminal/UI/LSP scenario.
local rows, tabs, windows = {}, {}, {}
local function record(label, fn)
  local ok, value = pcall(fn)
  rows[#rows + 1] = {label, ok, ok and value or tostring(value)}
end
for t = 1, 8 do
  if t > 1 then vim.cmd('tabnew') end
  vim.cmd('vsplit')
  vim.cmd('split')
  vim.cmd('vsplit')
  local tab = vim.api.nvim_get_current_tabpage()
  tabs[#tabs + 1] = tab
  for _,w in ipairs(vim.api.nvim_tabpage_list_wins(tab)) do
    vim.api.nvim_win_set_var(w, 'payload', {t, '한글🙂'})
    windows[#windows + 1] = w
  end
  for _,cfg in ipairs({
    {focusable=true,hide=false}, {focusable=false,hide=false},
    {focusable=true,hide=true}, {focusable=false,hide=true}
  }) do
    cfg.relative='editor'; cfg.row=2; cfg.col=2; cfg.width=9; cfg.height=3
    local w = vim.api.nvim_open_win(0, false, cfg)
    vim.api.nvim_win_set_var(w, 'payload', {t, cfg.hide, cfg.focusable})
    windows[#windows + 1] = w
  end
end
local function restcmd(tab)
  vim.api.nvim_set_current_tabpage(tab)
  local out = vim.fn.winrestcmd()
  local expected = ''
  for _,info in ipairs(vim.fn.getwininfo()) do
    if info.tabnr == vim.fn.tabpagenr() and info.winnr > 0 then
      local n = info.winnr
      expected = expected .. string.format('%dresize %d|vert %dresize %d|', n,vim.api.nvim_win_get_height(info.winid),n,vim.api.nvim_win_get_width(info.winid))
    end
  end
  assert(out == expected .. expected, 'winrestcmd must preserve two identical passes')
  return out
end
for _,tab in ipairs(tabs) do
  record('all:'..tab, function() return vim.fn.getwininfo() end)
  record('rest:'..tab, function() return restcmd(tab) end)
  for _,w in ipairs(windows) do
    record('id:'..tab..':'..w, function() return vim.fn.getwininfo(w) end)
  end
end
for i,w in ipairs(windows) do
  if i%8==5 or i%8==7 then
    vim.api.nvim_set_current_win(w)
    record('float-current:'..w, function() return vim.fn.getwininfo(w) end)
    record('rest-float:'..w, function() return restcmd(vim.api.nvim_get_current_tabpage()) end)
  end
end
for _,v in ipairs({0,-1,999999,'1000','missing',true,false,{}, {1},vim.NIL,1.5}) do
  record('arg:'..vim.inspect(v), function() return vim.fn.getwininfo(v) end)
end
local closed=windows[5]
vim.api.nvim_win_close(closed,true)
record('closed', function() return vim.fn.getwininfo(closed) end)
record('after-close-all', function() return vim.fn.getwininfo() end)
record('after-close-rest', function() return restcmd(tabs[1]) end)
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
