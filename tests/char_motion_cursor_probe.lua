-- Character motions call the Rust oneleft/oneright owners directly and resolve the
-- window and viewport once per step (perf round 4).
-- Compare cursor positions, curswant, skipcol and operator results for h/l/<Space>/<BS>,
-- <Left>/<Right> with counts over ASCII, CJK, emoji, combining and invalid bytes, tabs,
-- empty lines and buffer edges, with 'whichwrap', 'virtualedit', 'selection',
-- 'smoothscroll', folds and operators, in Normal, Visual and Insert mode.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local text = {
  'alpha beta.gamma(delta) -- foo_bar baz',
  '',
  '\tindented\twords  ',
  '日本語のテキスト 漢字かな mixed',
  'emoji 😀😀 x😀y  e\204\129tude caf\195\169',
  'invalid \255\254 bytes \195 here',
  '',
  'a',
  '    ',
  'last line here',
}
local function reset()
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
end
local function pos()
  local p = vim.api.nvim_win_get_cursor(0)
  local v = vim.fn.winsaveview()
  return {p[1], p[2], vim.fn.virtcol('.'), v.curswant, v.skipcol, v.topline}
end
local starts = {{1, 0}, {1, 20}, {2, 0}, {3, 0}, {3, 5}, {4, 3}, {4, 24}, {5, 6}, {5, 12}, {5, 20}, {6, 8}, {6, 19}, {8, 0}, {10, 13}}
local keys = {'l', 'h', ' ', '\b', '\128kr', '\128kl'}
local names = {'l', 'h', 'space', 'bs', 'right', 'left'}
for _, ww in ipairs({'', 'b,s', 'b,s,h,l,<,>'}) do
  for _, ve in ipairs({'', 'onemore', 'all'}) do
    for k, key in ipairs(keys) do
      record(('ww=%s ve=%s %s'):format(ww, ve, names[k]), function()
        reset()
        vim.o.whichwrap = ww
        vim.o.virtualedit = ve
        local out = {}
        for _, count in ipairs({1, 2, 5, 40, 300}) do
          for _, s in ipairs(starts) do
            vim.api.nvim_win_set_cursor(0, s)
            vim.cmd('normal! ' .. count .. key)
            out[#out + 1] = pos()
          end
        end
        vim.o.whichwrap = 'b,s'
        vim.o.virtualedit = ''
        return out
      end)
    end
  end
end
for _, ww in ipairs({'b,s', 'b,s,h,l'}) do
  for _, op in ipairs({'dl', 'd3l', 'd40l', 'dh', 'd5h', 'd40h', 'd ', 'd30 ', 'c3lX', 'y20l', 'd2\b', 'd9\b'}) do
    record(('ww=%s operator %s'):format(ww, vim.fn.strtrans(op)), function()
      vim.o.whichwrap = ww
      local out = {}
      for _, s in ipairs(starts) do
        reset()
        vim.api.nvim_win_set_cursor(0, s)
        vim.cmd('normal! ' .. op)
        vim.cmd('stopinsert')
        out[#out + 1] = {pos(), vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getreg('"')}
      end
      vim.o.whichwrap = 'b,s'
      return out
    end)
  end
end
record('visual', function()
  reset()
  local out = {}
  for _, sel in ipairs({'inclusive', 'exclusive', 'old'}) do
    vim.o.selection = sel
    for _, k in ipairs({'v3ly', 'v40ly', 'v5hy', 'v30 y', 'v4\by'}) do
      for _, s in ipairs({{1, 30}, {4, 6}, {5, 8}, {8, 0}}) do
        vim.api.nvim_win_set_cursor(0, s)
        vim.cmd('normal! ' .. k)
        out[#out + 1] = {pos(), vim.fn.getreg('"')}
      end
    end
    vim.o.virtualedit = 'block'
    vim.api.nvim_win_set_cursor(0, {1, 30})
    vim.cmd('normal! \0225l20ly')
    out[#out + 1] = {pos(), vim.fn.getreg('"')}
    vim.o.virtualedit = ''
  end
  vim.o.selection = 'inclusive'
  return out
end)
record('insert arrows', function()
  local out = {}
  for _, ww in ipairs({'b,s', 'b,s,[,]'}) do
    reset()
    vim.o.whichwrap = ww
    vim.api.nvim_win_set_cursor(0, {4, 3})
    vim.api.nvim_feedkeys('i' .. ('\128kr'):rep(50) .. 'X' .. ('\128kl'):rep(70) .. 'Y\27', 'ntx', false)
    out[#out + 1] = {pos(), vim.api.nvim_buf_get_lines(0, 0, -1, false)}
  end
  vim.o.whichwrap = 'b,s'
  return out
end)
record('folds', function()
  reset()
  vim.wo.foldmethod = 'manual'
  vim.o.whichwrap = 'b,s,h,l'
  local out = {}
  for _, fdo in ipairs({'hor', ''}) do
    vim.o.foldopen = fdo
    vim.cmd('normal! zE')
    vim.cmd('3,6fold')
    for _, k in ipairs({'2G$l', '2G3l', '7G0h', '7G2h', '3G5l', '3G2 '}) do
      vim.cmd('normal! ' .. k)
      out[#out + 1] = {pos(), vim.fn.foldclosed(4)}
      vim.cmd('normal! zE')
      vim.cmd('3,6fold')
    end
  end
  vim.cmd('normal! zE')
  vim.o.foldopen = 'block,hor,mark,percent,quickfix,search,tag,undo'
  vim.o.whichwrap = 'b,s'
  return out
end)
record('smoothscroll skipcol', function()
  vim.cmd('enew!')
  vim.o.columns = 40
  vim.o.lines = 8
  vim.wo.wrap = true
  vim.wo.smoothscroll = true
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {('abcdefghij'):rep(60), ('日本語'):rep(80), 'short'})
  local out = {}
  for _, so in ipairs({0, 2}) do
    vim.wo.scrolloff = so
    vim.api.nvim_win_set_cursor(0, {1, 0})
    vim.cmd('exe "normal! \\<C-E>\\<C-E>\\<C-E>"')
    out[#out + 1] = pos()
    for _, k in ipairs({'500l', '300h', '200 ', '100\b', '2G150l', '100h', '400h'}) do
      vim.cmd('normal! ' .. k)
      out[#out + 1] = pos()
    end
  end
  vim.wo.smoothscroll = false
  vim.wo.scrolloff = 0
  return out
end)
record('long run', function()
  local lines = {}
  for i = 1, 2000 do lines[i] = ('w%d x.y 日本 😀 '):format(i):rep(i % 4) end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.o.whichwrap = 'b,s,h,l'
  local out = {}
  vim.cmd('normal! gg30000 ') out[#out + 1] = pos()
  vim.cmd('normal! 20000l') out[#out + 1] = pos()
  vim.cmd('normal! G$40000h') out[#out + 1] = pos()
  vim.cmd('normal! 30000\b') out[#out + 1] = pos()
  vim.o.whichwrap = 'b,s'
  return out
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
