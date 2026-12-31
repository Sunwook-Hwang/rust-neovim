-- Classify the current option, including quickfix/location/terminal buffers.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function flags(q, t)
  local w = vim.fn.getwininfo(vim.fn.win_getid())[1]
  assert(w.quickfix == q and w.terminal == t, 'incorrect buffer classification')
  return {w.quickfix, w.loclist, w.terminal, vim.bo.buftype}
end
for _, kind in ipairs({'', 'nofile', 'nowrite', 'acwrite', 'prompt', 'help'}) do
  record(kind, function()
    vim.cmd('enew!'); vim.bo.buftype = kind
    local before = flags(0,0)
    vim.bo.buftype = ''
    return {before, flags(0,0)}
  end)
end
record('quickfix', function()
  vim.fn.setqflist({{text='test', lnum=1}})
  vim.cmd('copen'); local value = flags(1,0); vim.cmd('cclose'); return value
end)
record('location', function()
  vim.fn.setloclist(0, {{text='test', lnum=1}})
  vim.cmd('lopen'); local value = flags(1,0); vim.cmd('lclose'); return value
end)
record('terminal', function()
  vim.cmd('enew!')
  local channel = vim.api.nvim_open_term(0, {})
  vim.api.nvim_chan_send(channel, 'test')
  return flags(0,1)
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
