local ffi = require('ffi')
ffi.cdef[[
void *buflist_findnr(int);
extern void *curwin;
int diff_get_corresponding_line(void *, int);
int diff_lnum_win(int, void *);
bool diff_infold(void *, int);
]]
local api = vim.api
local wins, bufs, ptrs, rows = {}, {}, {}, {}
local function window(lines, diff)
  if #wins > 0 then vim.cmd.new() end
  local win = api.nvim_get_current_win()
  local buf = api.nvim_get_current_buf()
  api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  if diff then vim.cmd.diffthis() end
  wins[#wins + 1], bufs[#bufs + 1], ptrs[#ptrs + 1] = win, buf, ffi.C.curwin
end
window({ 'first', 'one', 'two', 'three', 'middle', 'gap', 'same', 'last' }, true)
window({ 'first', 'middle', 'gap', 'same', 'changed', 'last', 'after' }, true)
window({ 'first', 'one', 'middle', 'same', 'last' }, true)
window({ 'unrelated', 'outside' }, false)

local function compare(label)
  for i, win in ipairs(wins) do
    api.nvim_set_current_win(win)
    for _, cursor in ipairs({ 1, 3, 5 }) do
      local max = api.nvim_buf_line_count(bufs[i])
      api.nvim_win_set_cursor(win, { math.min(cursor, max), 0 })
      for j, target in ipairs(ptrs) do
        for line = 1, 10 do
          rows[#rows + 1] = { label, i, j, cursor, line,
            ffi.C.diff_get_corresponding_line(ffi.C.buflist_findnr(bufs[j]), line),
            ffi.C.diff_lnum_win(line, target), ffi.C.diff_infold(ptrs[i], line) }
        end
      end
    end
    for _, motion in ipairs({ ']c', '2]c', '[c', '4[c' }) do
      api.nvim_win_set_cursor(win, { math.min(4, api.nvim_buf_line_count(bufs[i])), 0 })
      vim.cmd('normal! ' .. motion)
      rows[#rows + 1] = { label, i, motion, api.nvim_win_get_cursor(win), vim.fn.getpos("''")[2] }
    end
  end
end
for _, context in ipairs({ 0, 2 }) do
  vim.o.diffopt = 'internal,filler,context:' .. context
  vim.cmd.diffupdate()
  compare('context' .. context)
end
api.nvim_buf_set_lines(bufs[1], 0, 1, false, { 'before', 'another' })
compare('edited')
vim.cmd('diffoff!')
compare('disabled')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
