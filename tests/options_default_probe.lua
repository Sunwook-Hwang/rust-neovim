-- Function contracts for bulk default application; no interactive UI workload.
local rows={}
local names={}
for name in pairs(vim.api.nvim_get_all_options_info()) do names[#names+1]=name end
table.sort(names)
local function snapshot(label)
  local values={}
  for _,name in ipairs(names) do
    local info=vim.api.nvim_get_option_info2(name,{})
    local ok,value=pcall(vim.api.nvim_get_option_value,name,{})
    values[#values+1]={name,ok,value,info.default,info.was_set,info.last_set_sid,info.last_set_linenr}
  end
  local windows={}
  for _,tab in ipairs(vim.api.nvim_list_tabpages()) do
    for _,win in ipairs(vim.api.nvim_tabpage_list_wins(tab)) do
      windows[#windows+1]={vim.api.nvim_win_get_height(win),vim.api.nvim_get_option_value('scroll',{win=win})}
    end
  end
  rows[#rows+1]={label,values,windows}
end
snapshot('startup')
vim.cmd('split')
vim.cmd('tabnew')
vim.cmd('split')
for _,flags in ipairs({'','local','global'}) do
  vim.cmd('setlocal shiftwidth=13 textwidth=29 cindent cino=>3 scroll=1')
  vim.cmd('setglobal shiftwidth=17 textwidth=31')
  vim.cmd('set all&') -- bulk path for both scopes
  snapshot('both-'..flags)
  vim.cmd('setlocal shiftwidth=13 textwidth=29 cindent cino=>3 scroll=1')
  vim.cmd('setglobal shiftwidth=17 textwidth=31')
  vim.cmd('set'..flags..' all&')
  snapshot('reset-'..flags)
end
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'))
f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
