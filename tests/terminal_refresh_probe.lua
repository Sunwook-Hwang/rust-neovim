-- Exercise terminal damage, size and cursor tracking in multiple windows and tabs.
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
run([[
 _G.tbuf=vim.api.nvim_get_current_buf()
 vim.bo.scrollback=20
 vim.cmd('vsplit | split')
 _G.send=function(first,last)
   for n=first,last do vim.api.nvim_chan_send(_G.chan,'line'..n..'\r\n') end
 end
]])
local function sample(label, first, last)
  run('_G.send(...)', first, last)
  assert(vim.wait(3000, function()
    return run(
      'return table.concat(vim.api.nvim_buf_get_lines(_G.tbuf,0,-1,true)):find(...,1,true)~=nil',
      'line' .. last
    )
  end))
  results[#results + 1] = {
    label,
    run([[
  vim.cmd('redraw!')
  local w={}
  for _,tab in ipairs(vim.api.nvim_list_tabpages()) do
   for _,win in ipairs(vim.api.nvim_tabpage_list_wins(tab)) do
    w[#w+1]={vim.api.nvim_win_get_cursor(win),vim.api.nvim_win_get_width(win),
      vim.api.nvim_win_get_height(win),vim.fn.getwininfo(win)[1].topline}
   end
  end
  local lines=vim.api.nvim_buf_get_lines(_G.tbuf,0,-1,true)
  return {w,#lines,lines[1],lines[#lines-1],vim.fn.mode()}
 ]]),
  }
end
sample('split normal mode', 1, 32)
api.nvim_chan_send(job, 'i')
assert(vim.wait(2000, function()
  return run('return vim.fn.mode()') == 't'
end))
run([[vim.api.nvim_chan_send(_G.chan,'\027[?25l\027[5 q')]])
sample('terminal mode cursor hidden', 33, 47)
fn.jobresize(job, 75, 21)
assert(vim.wait(3000, function()
  return run('return vim.o.columns') == 75
end))
run([[vim.api.nvim_chan_send(_G.chan,'\027[?25h\027[2 q')]])
sample('resized visible cursor', 48, 63)
api.nvim_chan_send(job, '\028\014')
assert(vim.wait(3000, function()
  return run('return vim.fn.mode()') == 'n'
end))
run([[vim.cmd('tab split | vsplit')]])
sample('same buffer across tabs', 64, 90)
run([[vim.cmd('tabclose | only | normal! gg')]])
sample('normal cursor at top', 91, 110)
vim.rpcnotify(rpc, 'nvim_command', 'qa!')
assert(fn.jobwait({ job }, 5000)[1] == 0)
fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
