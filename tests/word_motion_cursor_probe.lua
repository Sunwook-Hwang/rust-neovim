-- Word motions move the cursor through Rust cursor services directly (perf round 3).
-- Compare cursor positions and operator results for w/W/b/B/e/E/ge/gE with counts,
-- over ASCII, punctuation, CJK, emoji, combining and invalid bytes, blank and empty
-- lines, tabs, buffer edges, folds, 'iskeyword', 'virtualedit' and operators.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local text = {
  'alpha beta.gamma(delta) -- foo_bar baz',
  '',
  '   \t  indented\twords   ',
  '日本語のテキスト 漢字かな mixed日本語words',
  'emoji 😀😀 x😀y  e\204\129tude caf\195\169',
  'invalid \255\254 bytes \195 here',
  '',
  '',
  'a',
  'x.y,z;;w!!v  ??  ',
  '    ',
  'last line here',
}
local function reset()
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
end
local function pos() local p = vim.api.nvim_win_get_cursor(0) return {p[1], p[2], vim.fn.virtcol('.')} end
local motions = {'w', 'W', 'b', 'B', 'e', 'E', 'ge', 'gE'}
local starts = {{1, 0}, {1, 11}, {3, 3}, {4, 0}, {4, 9}, {5, 6}, {5, 14}, {6, 8}, {9, 0}, {10, 3}, {12, 13}, {12, 0}}
reset()
for _, m in ipairs(motions) do
  for _, count in ipairs({1, 2, 3, 7, 40}) do
    record(m .. ' x' .. count, function()
      local out = {}
      for _, s in ipairs(starts) do
        vim.api.nvim_win_set_cursor(0, s)
        vim.cmd('normal! ' .. count .. m)
        out[#out + 1] = pos()
      end
      return out
    end)
  end
end
for _, op in ipairs({'dw', 'd2w', 'dW', 'cwX', 'de', 'dE', 'db', 'dB', 'dge', 'yw', 'd3e', 'c2bY'}) do
  record('operator ' .. op, function()
    local out = {}
    for _, s in ipairs(starts) do
      reset()
      vim.api.nvim_win_set_cursor(0, s)
      vim.cmd('normal! ' .. op)
      vim.cmd('stopinsert')
      out[#out + 1] = {pos(), vim.api.nvim_buf_get_lines(0, s[1] - 1, s[1] + 1, false), vim.fn.getreg('"')}
    end
    return out
  end)
end
record('visual', function()
  reset()
  local out = {}
  for _, keys in ipairs({'v3wy', 'v2ey', 'Gv4by', 'vE2gEy'}) do
    vim.api.nvim_win_set_cursor(0, {4, 3})
    vim.cmd('normal! ' .. keys)
    out[#out + 1] = {pos(), vim.fn.getreg('"')}
  end
  vim.o.selection = 'exclusive'
  vim.api.nvim_win_set_cursor(0, {1, 0})
  vim.cmd('normal! v2ey')
  out[#out + 1] = {pos(), vim.fn.getreg('"')}
  vim.o.selection = 'inclusive'
  return out
end)
record('iskeyword', function()
  reset()
  vim.bo.iskeyword = '@,48-57,_,192-255,.,-,('
  local out = {}
  for _, m in ipairs({'w', 'e', 'b'}) do
    vim.api.nvim_win_set_cursor(0, {1, 0})
    vim.cmd('normal! 5' .. m)
    out[#out + 1] = pos()
  end
  vim.bo.iskeyword = '@,48-57,_,192-255'
  return out
end)
record('folds', function()
  reset()
  vim.wo.foldmethod = 'manual'
  vim.cmd('3,6fold')
  local out = {}
  for _, k in ipairs({'1G$w', '1G$3w', '12Gb', '12G3b', '2Ge', '12Gge'}) do
    vim.cmd('normal! ' .. k)
    out[#out + 1] = pos()
  end
  vim.cmd('normal! zE')
  return out
end)
record('virtualedit', function()
  reset()
  vim.o.virtualedit = 'all'
  local out = {}
  vim.api.nvim_win_set_cursor(0, {3, 0})
  vim.cmd('normal! 30|b')
  out[#out + 1] = pos()
  vim.cmd('normal! 50|w')
  out[#out + 1] = pos()
  vim.cmd('normal! 1G60|2e')
  out[#out + 1] = pos()
  vim.o.virtualedit = ''
  return out
end)
record('long run', function()
  local lines = {}
  for i = 1, 3000 do lines[i] = ('w%d x.y 日本 😀 '):format(i):rep(i % 4) end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  local out = {}
  vim.cmd('normal! gg5000w') out[#out + 1] = pos()
  vim.cmd('normal! 3000e') out[#out + 1] = pos()
  vim.cmd('normal! G$6000b') out[#out + 1] = pos()
  vim.cmd('normal! 2000ge') out[#out + 1] = pos()
  vim.cmd('normal! 1000W1000B1000E1000gE') out[#out + 1] = pos()
  return out
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
