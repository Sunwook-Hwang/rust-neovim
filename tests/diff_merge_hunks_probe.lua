local ffi = require('ffi')
ffi.cdef[[
extern void *curwin;
int diff_check_with_linestatus(void *, int, int *);
int diff_lnum_win(int, void *);
]]
local api = vim.api
local rows = {}
vim.o.hidden = true
vim.o.diffopt = 'internal,filler,context:100'
local function modified(edits)
  local lines = {}
  for i = 1, 18 do lines[i] = 'shared ' .. i end
  for _, change in ipairs(edits) do
    for _ = 1, change[2] do table.remove(lines, change[1]) end
    for j = change[3], 1, -1 do table.insert(lines, change[1], 'at ' .. change[1] .. '/' .. j) end
  end
  return lines
end
local texts = {
  modified({}),
  modified({ { 15, 1, 3 }, { 10, 2, 0 }, { 5, 1, 2 }, { 2, 0, 1 } }),
  modified({ { 4, 12, 2 } }),
  modified({ { 17, 1, 0 }, { 9, 3, 2 }, { 3, 4, 1 } }),
  modified({ { 16, 2, 4 }, { 10, 0, 2 }, { 6, 2, 2 } }),
}
for run, order in ipairs({ { 1, 2, 3, 4, 5 }, { 3, 1, 4, 2, 5 }, { 5, 4, 3, 2, 1 } }) do
  vim.cmd.tabnew()
  local wins, ptrs = {}, {}
  for i, idx in ipairs(order) do
    if i > 1 then vim.cmd.new() end
    api.nvim_buf_set_lines(0, 0, -1, false, texts[idx])
    vim.cmd.diffthis()
    wins[i], ptrs[i] = api.nvim_get_current_win(), ffi.C.curwin
    if i == 2 then
      vim.cmd.new()
      vim.cmd.diffthis()
      -- Keep a diff buffer in an interior slot until all later slots are allocated.
      wins.gap = api.nvim_get_current_win()
    end
  end
  api.nvim_win_call(wins.gap, function() vim.cmd.diffoff() end)
  vim.cmd.diffupdate()
  for i, win in ipairs(wins) do
    api.nvim_set_current_win(win)
    for line = 1, api.nvim_buf_line_count(0) + 1 do
      local status = ffi.new('int[1]')
      local fill = ffi.C.diff_check_with_linestatus(ffi.C.curwin, line, status)
      local mapped = {}
      for _, target in ipairs(ptrs) do mapped[#mapped + 1] = ffi.C.diff_lnum_win(line, target) end
      rows[#rows + 1] = { run, i, line, fill, status[0], mapped }
    end
  end
  vim.cmd('tabclose!')
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
