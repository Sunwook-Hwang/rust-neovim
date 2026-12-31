-- Record update events and rebuilt block positions across repeated anchored diffs.
local api, rows, events = vim.api, {}, {}
local names = {}
api.nvim_create_autocmd('DiffUpdated', {callback=function(ev)
  events[#events+1] = names[ev.buf] or 'unlisted'
end})
local function buffer(name, lines)
  local buf = api.nvim_get_current_buf()
  names[buf] = name
  api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  vim.cmd.diffthis()
  return buf
end
local function update(label, force)
  events = {}
  local ok, msg = pcall(vim.cmd, force and 'diffupdate!' or 'diffupdate')
  local result = {}
  for _, win in ipairs(api.nvim_tabpage_list_wins(0)) do
    local buf = api.nvim_win_get_buf(win)
    if names[buf] then
      result[#result+1] = api.nvim_win_call(win, function()
        local state = {names[buf]}
        for line=1,api.nvim_buf_line_count(buf) do
          state[#state+1] = {vim.fn.diff_filler(line), vim.fn.synIDattr(vim.fn.diff_hlID(line,1),'name')}
        end
        return state
      end)
    end
  end
  rows[#rows+1] = {label, ok, tostring(msg):match('E%d+') or '', vim.deepcopy(events), result}
end
update('no participants')
local a = buffer('original', {'zero','repeat','repeat','second','repeat','last'})
update('one participant',true)
vim.cmd.vnew()
local b = buffer('changed', {'new','repeat','second','repeat','repeat','last'})
update('two participants')
vim.cmd.vnew()
buffer('third', {'zero','repeat','addition','second','repeat','last'})
vim.o.diffopt = 'internal,filler,anchor'
for _, anchor in ipairs({'','2','5,2','2,2','1,3,$+1','0',''}) do
  vim.o.diffanchors = anchor
  update('anchors '..anchor,true)
end
api.nvim_set_option_value('diffanchors','2,4',{buf=a})
api.nvim_set_option_value('diffanchors','3',{buf=b})
update('unequal local counts')
vim.cmd.diffoff()
update('after slot removal')
api.nvim_buf_set_lines(b,0,-1,false,api.nvim_buf_get_lines(a,0,-1,false))
vim.o.diffanchors = ''
update('clear previous blocks')
update('repeat identical diff')
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
