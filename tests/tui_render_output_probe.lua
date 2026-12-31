-- Render on a PTY and compare the terminal bytes produced by Nvim's screenshot API.
local socket, received = vim.fn.tempname(), ''
local job = vim.fn.jobstart({vim.v.progpath, '-u', 'NONE', '-i', 'NONE', '--listen', socket}, {
  pty = true, width = 67, height = 13, env = {TERM = 'xterm-256color'},
  on_stdout = function(_, lines) received = received .. table.concat(lines, '\n') end,
})
assert(job > 0)
local rpc
assert(vim.wait(5000, function()
  local ok, ch = pcall(vim.fn.sockconnect, 'pipe', socket, {rpc = true})
  if ok and ch > 0 then rpc = ch return true end
end))
local function exec(code, args) return vim.rpcrequest(rpc, 'nvim_exec_lua', code, args or {}) end
local function wait_for(bytes)
  assert(vim.wait(5000, function() return received:find(bytes, 1, true) ~= nil end))
end
exec([[
  vim.cmd('set laststatus=0 noruler noshowcmd noshowmode nonumber scrolloff=0')
  vim.o.fillchars = 'eob:~'
  vim.api.nvim_set_hl(0, 'Probe', {fg = 0x55bbcc, bg = 0x223344, bold = true, underline = true})
  _G.ns = vim.api.nvim_create_namespace('Probe')
  local lines = {}
  for i = 1, 80 do lines[i] = ('row%02d: 界▦ αβ %s'):format(i, ('ab'):rep(i % 11)) end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
]])
local result = {}
local function snapshot(cmd, index)
  local path = vim.fn.tempname()
  local fence = '\027]777;screenshot-' .. index .. '\007'
  received = ''
  exec([[
    local cmd, path, fence = ...
    vim.cmd(cmd)
    vim.cmd('redraw!')
    vim.api.nvim__screenshot(path)
    vim.api.nvim_ui_send(fence)
  ]], {cmd, path, fence})
  wait_for(fence)
  local f = assert(io.open(path, 'rb'))
  local bytes = f:read('*a')
  f:close()
  vim.fn.delete(path)
  assert(bytes:match('^%d+,%d+\n') and #bytes > 150)
  result[#result+1] = {#bytes, vim.fn.sha256(bytes)}
end
for i, cmd in ipairs({'normal! gg', 'normal! 30Gzt', 'normal! 21Gzb',
  'set termguicolors', 'vsplit | wincmd l', 'wincmd h | only!'}) do snapshot(cmd, i) end
exec([[
  vim.api.nvim_buf_set_extmark(0, _G.ns, 0, 1, {end_col=3, hl_group='Probe', url='https://example.test/'..('z'):rep(65536)})
]])
snapshot('normal! gg', 'long-url')
exec([[
  vim.api.nvim_buf_clear_namespace(0, _G.ns, 0, -1)
  local lines = {
    ('x'):rep(66) .. '界' .. ('y'):rep(66) .. 'α',
    '                 first' .. (' '):rep(36),
    ('■α'):rep(65) .. 'á',
  }
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
]])
for i, cmd in ipairs({'set wrap ambiwidth=single', 'set ambiwidth=double',
  'normal! G$', 'set nowrap | normal! 1G$', 'set wrap | normal! 3G0'}) do
  snapshot(cmd, 'width-' .. i)
end
for i, size in ipairs({{42, 9}, {93, 17}, {67, 13}}) do
  vim.fn.jobresize(job, size[1], size[2])
  assert(vim.wait(2500, function()
    return exec('return vim.o.columns == select(1, ...) and vim.o.lines == select(2, ...)', size)
  end))
  snapshot(i == 2 and 'vsplit | wincmd l' or 'only!', 'resize-' .. i)
end
exec([[
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {('1234'):rep(16)})
  local styles = {'bold', 'italic', 'reverse', 'standout', 'underline', 'undercurl',
    'underdouble', 'underdotted', 'underdashed', 'strikethrough', 'altfont', 'dim',
    'blink', 'conceal', 'overline'}
  for i, style in ipairs(styles) do
    local hl = {fg=0x224466, bg=0xaabbcc, sp=0x123456, ctermfg=90+i, ctermbg=30+i}
    hl[style] = true
    local group = 'ProbeStyle' .. i
    vim.api.nvim_set_hl(0, group, hl)
    vim.api.nvim_buf_set_extmark(0, _G.ns, 0, 4*i-4,
      {end_col=4*i-2, hl_group=group, url='https://example.test/'..(i%5)})
  end
]])
for i, cmd in ipairs({'set termguicolors', 'set notermguicolors'}) do
  snapshot(cmd .. ' | normal! gg0', 'attributes-' .. i)
end
for _, n in ipairs({65534,65535,65536,80000}) do
  local seq = '\027]777;' .. ('a'):rep(n) .. '\007'
  received = ''
  exec('vim.api.nvim_ui_send(...)', {seq})
  wait_for(seq)
  result[#result+1] = n
end
vim.rpcnotify(rpc, 'nvim_command', 'qa!')
assert(vim.fn.jobwait({job},5000)[1] == 0)
vim.fn.writefile({vim.json.encode(result)},assert(vim.env.REOVIM_REPORT))
