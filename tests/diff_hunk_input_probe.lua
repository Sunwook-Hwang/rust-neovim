-- Drive the actual external diff reader through 'diffexpr', then exercise xdiff output.
local api = vim.api
local rows = {}
vim.o.diffopt = 'filler,context:30'
vim.cmd([[
  function! HunkInputProbe()
    let data = readfile(v:fname_in) ==# ['line1'] ? ['1c1'] : g:hunk_data
    call writefile(data, v:fname_out)
  endfunction
]])
vim.g.hunk_data = {}
vim.o.diffexpr = 'HunkInputProbe()'
local left = api.nvim_get_current_win()
api.nvim_buf_set_lines(0, 0, -1, false, { 'left', 'two', 'three', 'four', 'five', 'six' })
vim.cmd.diffthis()
vim.cmd.vnew()
local right = api.nvim_get_current_win()
api.nvim_buf_set_lines(0, 0, -1, false, { 'right', 'two', 'added', 'three', 'four', 'six' })
vim.cmd.diffthis()
local function snapshot(label)
  vim.cmd.diffupdate()
  for side, win in ipairs({ left, right }) do
    api.nvim_win_call(win, function()
      for n = 1, api.nvim_buf_line_count(0) + 1 do
        rows[#rows + 1] = { label, side, n, vim.fn.diff_filler(n),
          vim.fn.synIDattr(vim.fn.diff_hlID(n, 1), 'name') }
      end
    end)
  end
end
local cases = {
  { 'ed', { '1c1', '2a3', '5d5' } },
  { 'unified', { '@@ -1 +1 @@', '@@ -2,0 +3 @@', '@@ -5 +5,0 @@' } },
  { 'header pair', { 'preamble', '--- a', '+++ b', '@@ -2,2 +2,3 @@ context' } },
  { 'ed ranges', { '1,2c1,3', '< line', '---', '> line', '5,6d6' } },
  { 'empty', {} },
  { 'malformed ed', { '3,1c2', '1c4,2', '2x2', '2a3' } },
  { 'malformed unified', { '@@ wrong', '@@ -1 x1 @@', '@@ -2 +3', '4c4' } },
  { 'failed header pair', { '--- a', '1c1', '2a3' } },
  { 'failed first hunk', { '--- a', '+++ b', '1c1', '2a3' } },
  { 'truncated line', { string.rep('w', 80), '@@ -1 +1 @@ ' .. string.rep('x', 75), '@@ -2 +2 @@' } },
  { 'zero lines', { '@@ -0,0 +0,1 @@' } },
}
for _, case in ipairs(cases) do
  vim.g.hunk_data = case[2]
  snapshot(case[1])
end
vim.o.diffexpr = ''
vim.o.diffopt = 'internal,filler,context:30'
snapshot('internal')
-- More than the initial garray capacity, so later callbacks append after growth.
for side, win in ipairs({ left, right }) do
  local lines = {}
  for n = 1, 240 do
    lines[n] = n % 2 == 0 and 'common ' .. n or side .. ':' .. n
  end
  api.nvim_buf_set_lines(api.nvim_win_get_buf(win), 0, -1, false, lines)
end
snapshot('internal many hunks')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
