-- Appending lines updates the per-buffer chunk sizes through a fast path (perf round 5).
-- Compare line2byte(), byte2line(), wordcount() and `go` after reads, puts, appends,
-- inserts, deletes, undo and redo that cross the 400- and 800-line chunk limits, append
-- at the end and in the middle, and alternate between buffers.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function lines(n, seed)
  local t = {}
  for i = 1, n do
    local k = (i * 7 + seed) % 23
    t[i] = k == 0 and '' or (('x%d '):format(i)):rep(k % 5 + 1) .. ('日本'):rep(k % 3)
  end
  return t
end
local function offsets()
  local last = vim.fn.line('$')
  local out = {last = last, bytes = vim.fn.wordcount().bytes, eof = vim.fn.line2byte(last + 1)}
  local step = math.max(1, math.floor(last / 97))
  local l2b, b2l = {}, {}
  for l = 1, last, step do l2b[#l2b + 1] = vim.fn.line2byte(l) end
  l2b[#l2b + 1] = vim.fn.line2byte(last)
  local total = out.eof > 0 and out.eof or 1
  for b = 1, total, math.max(1, math.floor(total / 89)) do b2l[#b2l + 1] = vim.fn.byte2line(b) end
  out.l2b, out.b2l = l2b, b2l
  local probe = math.max(1, math.floor(total / 3))
  vim.cmd('normal! ' .. probe .. 'go')
  out.go = vim.api.nvim_win_get_cursor(0)
  return out
end
local function fresh()
  vim.cmd('enew!')
  vim.bo.bufhidden = 'wipe'
end
record('read file', function()
  local f = vim.fn.tempname()
  vim.fn.writefile(lines(5003, 1), f)
  vim.cmd('silent edit! ' .. vim.fn.fnameescape(f))
  local out = offsets()
  vim.cmd('enew!')
  return out
end)
for _, n in ipairs({1, 399, 400, 401, 799, 800, 801, 1203, 2600}) do
  record('append at end ' .. n, function()
    fresh()
    vim.api.nvim_buf_set_lines(0, 0, -1, false, lines(10, n))
    vim.fn.append('$', lines(n, n))
    local a = offsets()
    vim.fn.append(5, lines(n, n + 1))
    return {a, offsets()}
  end)
end
record('append one at a time', function()
  fresh()
  for i = 1, 1700 do vim.fn.append(i - 1, ('line %d'):format(i) .. ('.'):rep(i % 11)) end
  local a = offsets()
  for i = 1, 900 do vim.fn.append(300 + i, 'mid ' .. i) end
  return {a, offsets()}
end)
record('alternate buffers', function()
  fresh()
  local b1 = vim.api.nvim_get_current_buf()
  vim.cmd('new')
  local b2 = vim.api.nvim_get_current_buf()
  for i = 1, 1200 do
    vim.fn.appendbufline(b1, i - 1, 'one ' .. i)
    vim.fn.appendbufline(b2, i - 1, ('two %d '):format(i):rep(i % 4 + 1))
  end
  local out = {offsets()}
  vim.cmd('wincmd p')
  out[2] = offsets()
  vim.cmd('only!')
  vim.api.nvim_buf_delete(b2, {force = true})
  return out
end)
record('put registers', function()
  fresh()
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines(2000, 3))
  vim.cmd('normal! gg')
  vim.cmd('normal! 1000yy')
  local out = {}
  vim.cmd('normal! Gp') out[#out + 1] = offsets()
  vim.cmd('normal! 500Gp') out[#out + 1] = offsets()
  vim.cmd('normal! ggP') out[#out + 1] = offsets()
  vim.cmd('normal! G3p') out[#out + 1] = offsets()
  return out
end)
record('delete insert undo redo', function()
  fresh()
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines(3000, 5))
  vim.bo.undolevels = 1000
  local out = {}
  vim.cmd('silent 100,1300d') out[#out + 1] = offsets()
  vim.fn.append(50, lines(900, 6)) out[#out + 1] = offsets()
  vim.cmd('silent undo') out[#out + 1] = offsets()
  vim.cmd('silent undo') out[#out + 1] = offsets()
  vim.cmd('silent redo') out[#out + 1] = offsets()
  vim.cmd('silent redo') out[#out + 1] = offsets()
  vim.cmd('silent %s/x1/YY/g') out[#out + 1] = offsets()
  vim.fn.append('$', lines(850, 7)) out[#out + 1] = offsets()
  return out
end)
record('empty buffer growth', function()
  fresh()
  local out = {offsets()}
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {''})
  for i = 1, 820 do vim.api.nvim_buf_set_lines(0, -1, -1, false, {''}) end
  out[#out + 1] = offsets()
  vim.cmd('silent %d')
  vim.fn.append(0, lines(1600, 8))
  out[#out + 1] = offsets()
  return out
end)
record('read into buffer', function()
  local f = vim.fn.tempname()
  vim.fn.writefile(lines(2500, 9), f)
  fresh()
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines(700, 10))
  vim.cmd('silent 350read ' .. vim.fn.fnameescape(f))
  local a = offsets()
  vim.cmd('silent $read ' .. vim.fn.fnameescape(f))
  return {a, offsets()}
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
