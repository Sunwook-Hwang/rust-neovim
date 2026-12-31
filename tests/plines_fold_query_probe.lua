-- Window line heights ask the fold owner directly, through a frameless no-fold fast path
-- (perf round 6). Compare line heights, botline, scrolling and fold queries with and without
-- folds, with folds that must be recomputed first, with 'wrap' on and off and with
-- 'foldenable' off.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
vim.o.columns = 60
vim.o.lines = 20
local function text()
  local t = {}
  for i = 1, 400 do
    local depth = (i % 7 < 3) and 0 or ((i % 7 < 5) and 4 or 8)
    local body = (i % 9 == 0) and ('long %d '):format(i):rep(30) or ('line %d'):format(i)
    if i % 13 == 0 then body = '' end
    t[i] = (' '):rep(depth) .. body .. ((i % 50 == 1) and ' {{{' or (i % 50 == 0) and ' }}}' or '')
  end
  return t
end
local function view()
  local v = vim.fn.winsaveview()
  local h = vim.api.nvim_win_text_height(0, {start_row = 0, end_row = math.min(120, vim.fn.line('$') - 1)})
  return {
    top = v.topline, lnum = v.lnum, col = v.col, skip = v.skipcol, fill = v.topfill,
    bot = vim.fn.line('w$'), winline = vim.fn.winline(), height = h.all, fillh = h.fill,
    closed = {vim.fn.foldclosed(10), vim.fn.foldclosed(55), vim.fn.foldclosedend(55), vim.fn.foldlevel(60)},
  }
end
local function steps()
  local out = {}
  for _, k in ipairs({'gg', '\6', '\6', '\4', '\21', '\2', '200Gzt', '200Gzb', '120Gzz', '50%', 'G', '10gj', '7gk', 'gg30j'}) do
    vim.cmd('exe "normal! ' .. k:gsub('\\', '\\\\') .. '"')
    out[#out + 1] = view()
  end
  return out
end
for _, wrap in ipairs({true, false}) do
  for _, method in ipairs({'manual-none', 'manual', 'indent', 'marker', 'expr', 'nofoldenable'}) do
    record(('wrap=%s %s'):format(wrap, method), function()
      vim.cmd('enew!')
      vim.api.nvim_buf_set_lines(0, 0, -1, false, text())
      vim.wo.wrap = wrap
      vim.wo.foldenable = true
      vim.wo.foldlevel = 0
      if method == 'manual' then
        vim.wo.foldmethod = 'manual'
        vim.cmd('5,40fold | 50,90fold | 60,70fold | 200,260fold')
      elseif method == 'indent' or method == 'marker' then
        vim.wo.foldmethod = method
      elseif method == 'expr' then
        vim.wo.foldexpr = 'indent(v:lnum)/4'
        vim.wo.foldmethod = 'expr'
      elseif method == 'nofoldenable' then
        vim.wo.foldmethod = 'indent'
        vim.wo.foldenable = false
      else
        vim.wo.foldmethod = 'manual'
      end
      local out = {steps()}
      -- Edit so that folds must be updated before the next query.
      vim.api.nvim_buf_set_lines(0, 30, 30, false, {'        inserted', '        inserted 2'})
      vim.api.nvim_buf_set_lines(0, 100, 104, false, {})
      out[#out + 1] = steps()
      vim.cmd('normal! zR')
      out[#out + 1] = view()
      vim.cmd('normal! zM')
      out[#out + 1] = view()
      vim.wo.foldmethod = 'manual'
      vim.cmd('normal! zE')
      return out
    end)
  end
end
record('set_lines botline', function()
  vim.cmd('enew!')
  vim.wo.wrap = true
  vim.wo.foldmethod = 'manual'
  local out = {}
  for i = 0, 300 do
    vim.api.nvim_buf_set_lines(0, i, i, false, {('row %d '):format(i):rep(i % 17)})
    if i % 25 == 0 then out[#out + 1] = view() end
  end
  vim.cmd('normal! G')
  out[#out + 1] = view()
  return out
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
