-- Compare scrollback lines, Unicode cells and per-column attributes from a real terminal display.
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
local function snapshot(label)
  results[#results + 1] = {
    label,
    run([[
  vim.cmd('redraw!')
  local screen={}
  for row=1,math.min(vim.o.lines-2,12) do
   local line={}
   for col=1,math.min(vim.o.columns,30) do
    line[#line+1]={vim.fn.screenstring(row,col),vim.fn.screenattr(row,col)}
   end
   screen[row]=line
  end
  return {vim.api.nvim_buf_get_lines(0,0,-1,true),screen}
 ]]),
  }
end
run([[vim.bo.scrollback=9]])
local function send(s)
  run('vim.api.nvim_chan_send(_G.chan,...)', s)
end
local function wait_text(text)
  assert(
    vim.wait(3000, function()
      return run(
        'return table.concat(vim.api.nvim_buf_get_lines(0,0,-1,true)):find(...,1,true)~=nil',
        text
      )
    end),
    text
  )
end
local function paint(start, last)
  local rows = {}
  for n = start, last do
    rows[#rows + 1] = string.format('row%03d ', n)
      .. (n % 2 == 0 and '界' or 'á')
      .. '\027[1;3;7;9;38;5;95mA\027[0m'
  end
  send(table.concat(rows, '\r\n') .. '\r\n')
  wait_text(string.format('row%03d', last))
end
paint(1, 34)
snapshot('scrollback full')
run([[vim.cmd('normal! gg')]])
snapshot('scrollback first')
run([[vim.bo.scrollback=3]])
snapshot('scrollback shrunk')
run([[vim.bo.scrollback=14;vim.cmd('normal! G')]])
for i, size in ipairs({ { 42, 10 }, { 80, 22 }, { 37, 9 }, { 59, 15 } }) do
  fn.jobresize(job, size[1], size[2])
  assert(vim.wait(3000, function()
    return run('return vim.o.lines') == size[2]
  end))
  paint(i * 10 + 70, i * 10 + 80)
  snapshot('resize ' .. i)
end
send('\027[?1049hALT SCREEN')
wait_text('ALT SCREEN')
snapshot('alternate')
send('\027[?1049l')
wait_text('row120')
snapshot('restored')
send('\027[3J\027[H\027[2J\027[1;2;3;4;5;7;8;9;53;38;2;10;18;59;48;5;211mAttributes\027[0m')
send('\027[4:2mD\027[4:3mC\027[0m\027]8;;https://example.test/row\027\\URL\027]8;;\027\\')
wait_text('Attributes')
snapshot('color and URL')
vim.rpcnotify(rpc, 'nvim_command', 'qa!')
assert(fn.jobwait({ job }, 5000)[1] == 0)
fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
