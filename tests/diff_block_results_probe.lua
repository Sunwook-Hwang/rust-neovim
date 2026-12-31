-- Exercise sparse buffer slots through editor queries and a ranged diffget.
local api = vim.api
local rows = {}
local function window(lines)
  local win = api.nvim_get_current_win()
  api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.cmd.diffthis()
  return win
end
local windows = { window({ 'top', 'repeat', 'left', 'repeat', 'tail' }) }
for _, lines in ipairs({
  { 'unused' },
  { 'top', ' repeat', 'middle', 'line', 'repeat', 'tail' },
  { 'top', 'repeat', 'tail' },
}) do
  vim.cmd.new()
  windows[#windows + 1] = window(lines)
end
api.nvim_win_call(windows[2], function() vim.cmd.diffoff() end)

local function snapshot(label)
  vim.cmd.diffupdate()
  vim.cmd('redraw!')
  for _, slot in ipairs({ 1, 3, 4 }) do
    api.nvim_win_call(windows[slot], function()
      local lines = api.nvim_buf_get_lines(0, 0, -1, false)
      for n = 1, #lines + 1 do
        local group = vim.fn.synIDattr(vim.fn.diff_hlID(n, 1), 'name')
        rows[#rows + 1] = { label, slot, n, lines[n] or '', vim.fn.diff_filler(n), group }
      end
    end)
  end
end
for _, options in ipairs({
  'internal,filler',
  'internal,filler,linematch:1',
  'internal,filler,linematch:60',
  'internal,filler,linematch:60,iwhiteall',
  'internal,linematch:60',
}) do
  vim.o.diffopt = options
  snapshot(options)
end
local source = api.nvim_win_get_buf(windows[3])
api.nvim_win_call(windows[1], function()
  vim.cmd('2,4diffget ' .. source)
end)
snapshot('diffget')
api.nvim_buf_set_lines(source, 0, -1, false, {})
snapshot('empty source')
-- Scroll across separated groups with leading insertions and adjacent empty blocks.
for _, slot in ipairs({ 1, 3, 4 }) do
  local lines = {}
  for n = 1, 55 do
    if n % 9 ~= slot then lines[#lines + 1] = 'shared ' .. n end
    if n % 12 == slot then
      lines[#lines + 1] = 'extra ' .. slot
      lines[#lines + 1] = 'extra again'
    end
  end
  api.nvim_buf_set_lines(api.nvim_win_get_buf(windows[slot]), 0, -1, false, lines)
end
api.nvim_set_current_win(windows[1])
for _, option in ipairs({ 'filler,', '' }) do
  vim.o.diffopt = 'internal,' .. option .. 'linematch:60,context:100'
  vim.cmd.diffupdate()
  for n = 1, 45, 3 do
    vim.cmd('normal! ' .. n .. 'Gzt')
    vim.cmd.syncbind()
    vim.cmd('redraw!')
    for _, slot in ipairs({ 1, 3, 4 }) do
      local view = api.nvim_win_call(windows[slot], vim.fn.winsaveview)
      rows[#rows + 1] = { 'scroll', option, n, slot, view.topline, view.topfill }
    end
  end
end
-- Rebuild lists with cached inline changes, then close the tab and reuse its slots.
for cycle = 1, 4 do
  vim.cmd.tabnew()
  local left = window({ 'start', 'abc def', 'unchanged', 'xyz', 'end' })
  vim.cmd.vnew()
  local right = window({ 'start', 'abd def', 'unchanged', 'yzz', 'end' })
  vim.o.diffopt = 'internal,filler,linematch:60,inline:char,context:1'
  for edit = 1, 3 do
    vim.cmd.diffupdate()
    vim.cmd('redraw!')
    for _, win in ipairs({ left, right }) do
      api.nvim_win_call(win, function()
        vim.cmd('normal! Gzt')
        local view = vim.fn.winsaveview()
        rows[#rows + 1] = { 'lifetime', cycle, edit, view.topline, view.topfill,
          vim.fn.foldclosed(2), vim.fn.synIDattr(vim.fn.diff_hlID(2, 3), 'name') }
      end)
    end
    api.nvim_buf_set_lines(api.nvim_win_get_buf(left), 1, 2, false,
      edit % 2 == 1 and { 'abd def', 'inserted' } or {})
  end
  vim.cmd('tabclose!')
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
