-- Drive libvterm key and mouse encodings in normal and application keypad modes.
local api, fn = vim.api, vim.fn
local socket, results = fn.tempname(), {}
local tail = ''
local job = fn.jobstart({ vim.v.progpath, '-u', 'NONE', '-i', 'NONE', '--listen', socket }, {
  pty = true,
  width = 63,
  height = 16,
  env = { TERM = 'xterm-256color' },
  on_stdout = function(id, lines)
    tail = tail .. table.concat(lines, '\n')
    while true do
      local _, last = tail:find('\027[c', 1, true)
      if not last then
        break
      end
      tail = tail:sub(last + 1)
      api.nvim_chan_send(id, '\027[?1;2c')
    end
  end,
})
assert(job > 0)
local rpc
assert(vim.wait(5000, function()
  local ok, ch = pcall(fn.sockconnect, 'pipe', socket, { rpc = true })
  if ok and ch > 0 then
    rpc = ch
    return true
  end
end))
local function run(code, ...)
  return vim.rpcrequest(rpc, 'nvim_exec_lua', code, { ... })
end
run([[
_G.input = {}
_G.take = function()
 local old=_G.input;_G.input={};return old
end
_G.open = function(crlf)
 vim.cmd('enew!')
 _G.chan=vim.api.nvim_open_term(0,{force_crlf=crlf,on_input=function(_,_,_,bytes)
   table.insert(_G.input,vim.text.hexencode(bytes))
 end})
end
_G.open(false)
]])
api.nvim_chan_send(job, 'i')
assert(vim.wait(3000, function()
  return run('return vim.fn.mode()') == 't'
end))
local keys = {
  'a',
  '界',
  '<C-a>',
  '<C-z>',
  '<C-Space>',
  '<Alt-a>',
  '<BS>',
  '<Tab>',
  '<S-Tab>',
  '<CR>',
  '<Up>',
  '<S-Up>',
  '<Down>',
  '<S-Down>',
  '<Left>',
  '<C-Left>',
  '<S-Left>',
  '<Right>',
  '<C-Right>',
  '<Home>',
  '<S-Home>',
  '<C-Home>',
  '<End>',
  '<S-End>',
  '<C-End>',
  '<Insert>',
  '<Del>',
  '<PageUp>',
  '<PageDown>',
  '<kPoint>',
  '<kEnter>',
  '<kPlus>',
  '<kMinus>',
  '<kMultiply>',
  '<kDivide>',
  '<kHome>',
  '<kEnd>',
  '<kPageUp>',
  '<kPageDown>',
  '<Help>',
  '<Ignore>',
}
for i = 0, 9 do
  keys[#keys + 1] = '<k' .. i .. '>'
end
for i = 1, 63 do
  keys[#keys + 1] = '<F' .. i .. '>'
end
for i = 1, 12 do
  keys[#keys + 1] = '<S-F' .. i .. '>'
end
for _, app in ipairs({ false, true }) do
  run('vim.api.nvim_chan_send(_G.chan,...)', app and '\027[?1h\027=' or '\027[?1l\027>')
  for _, key in ipairs(keys) do
    run('_G.take(); vim.api.nvim_input(...)', key .. '$')
    assert(
      vim.wait(2000, function()
        return run('return _G.input[#_G.input]') == '24'
      end),
      key
    )
    results[#results + 1] = { app, key, run('return _G.take()') }
  end
end
run([[vim.api.nvim_chan_send(_G.chan,'\027[?1002h\027[?1006h');_G.take()]])
for _, button in ipairs({ 'left', 'middle', 'right', 'x1', 'x2', 'wheel' }) do
  for _, action in
    ipairs(
      button == 'wheel' and { 'up', 'down', 'left', 'right' } or { 'press', 'drag', 'release' }
    )
  do
    vim.rpcrequest(rpc, 'nvim_input_mouse', button, action, 'S', 0, 3, 5)
    vim.rpcrequest(rpc, 'nvim_input', '$')
    assert(
      vim.wait(2000, function()
        return run('return _G.input[#_G.input]') == '24'
      end),
      button .. action
    )
    results[#results + 1] = { button, action, run('return _G.take()') }
  end
end
vim.rpcnotify(rpc, 'nvim_command', 'qa!')
assert(fn.jobwait({ job }, 5000)[1] == 0)
fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
