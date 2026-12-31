local api, records = vim.api, {}
local windows = { api.nvim_get_current_win() }
vim.cmd.vnew()
windows[2] = api.nvim_get_current_win()
local events = {}
api.nvim_create_autocmd('OptionSet', { pattern = 'diff', callback = function()
  events[#events + 1] = { vim.v.option_old, vim.v.option_new, vim.fn.winnr() }
end })
local function snapshot(label)
  local state = {}
  for i, win in ipairs(windows) do
    state[i] = api.nvim_win_call(win, function()
      local o = vim.wo
      return {o.diff, o.scrollbind, o.cursorbind, o.wrap, o.foldmethod, o.foldcolumn,
              o.foldlevel, o.foldenable}
    end)
  end
  records[#records+1] = {label, state, vim.o.scrollopt, events}
  events = {}
end
for _, follow in ipairs({false, true}) do
  for column = 0, 9 do
    vim.o.diffopt = 'internal,filler,foldcolumn:' .. column .. (follow and ',followwrap' or '')
    for i, win in ipairs(windows) do
      api.nvim_win_call(win, function()
        vim.cmd('setlocal foldmethod=' .. (i == 1 and 'manual' or 'marker'))
        vim.wo.foldenable = column % 2 == 0
        vim.wo.foldcolumn = tostring(9-column)
        vim.wo.foldlevel = column
        vim.wo.scrollbind = column % 3 == 0
        vim.wo.cursorbind = i == 1
        vim.wo.wrap = column % 2 == 1
        vim.cmd.diffthis()
        vim.cmd.diffthis()
      end)
    end
    snapshot('both')
    api.nvim_win_call(windows[1], function()
      if column % 2 == 1 then vim.wo.foldlevel = 5 end
      vim.cmd.diffoff()
    end)
    snapshot('one')
    vim.cmd('diffoff!')
    snapshot('none')
  end
end
vim.fn.writefile({vim.json.encode(records)}, assert(vim.env.REOVIM_REPORT))
