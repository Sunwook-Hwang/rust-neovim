-- A real TUI delivers paste, keyboard and focus events to the embedded terminal.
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
for _, bracketed in ipairs({ false, true }) do
  run([[vim.api.nvim_chan_send(_G.chan,...)]], bracketed and '\027[?2004h' or '\027[?2004l')
  for _, filter in ipairs({ '', 'BS', 'HT', 'FF', 'ESC', 'DEL', 'C0', 'C1', 'BS,HT,FF,ESC,DEL,C0,C1' }) do
    results[#results + 1] = run(
      [[
   vim.o.termpastefilter=...
   local bytes='x\001\008\009\012\027\127'..vim.fn.nr2char(0x80)..vim.fn.nr2char(0x9f)..'界'
   _G.take()
   vim.api.nvim_paste(bytes..'\nlong long line',false,1)
   vim.api.nvim_paste('mid\n',false,2)
   vim.api.nvim_paste('end',false,3)
   return _G.take()
  ]],
      filter
    )
  end
end
-- Capture ordinary key delivery through the OS PTY and the emulated terminal.
api.nvim_chan_send(job, 'i')
assert(vim.wait(3000, function()
  return run('return vim.fn.mode()') == 't'
end))
run('_G.take()')
api.nvim_chan_send(job, 'raw\027[A界')
assert(vim.wait(3000, function()
  return run('return table.concat(_G.input):find("E7958C",1,true)~=nil')
end))
results[#results + 1] = run('return _G.take()')
api.nvim_chan_send(job, '\028\014')
assert(vim.wait(3000, function()
  return run('return vim.fn.mode()') == 'n'
end))
for _, crlf in ipairs({ false, true }) do
  run(
    [[_G.open(...); vim.api.nvim_chan_send(_G.chan, '\027[?2026hfirst\nsecond\r\nthird\nlast\027[?2026l')]],
    crlf
  )
  assert(vim.wait(3000, function()
    return run(
      'return table.concat(vim.api.nvim_buf_get_lines(0,0,-1,true)):find("last",1,true) ~= nil'
    )
  end))
  results[#results + 1] = run('return vim.api.nvim_buf_get_lines(0,0,4,true)')
end
vim.rpcnotify(rpc, 'nvim_command', 'qa!')
assert(fn.jobwait({ job }, 5000)[1] == 0)
fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
