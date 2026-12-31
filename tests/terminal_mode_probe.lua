-- Compare terminal-mode state changes, key routing and saved window options.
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
_G.inputs={}
_G.events={}
_G.mark=0
_G.open=function(name)
 local channel=vim.api.nvim_open_term(0,{on_input=function(_,_,_,bytes) inputs[#inputs+1]={name,vim.text.hexencode(bytes)} end})
 vim.api.nvim_chan_send(channel,name)
 vim.wo.cursorline=true
 vim.wo.cursorlineopt='both,number'
 vim.wo.cursorcolumn=true
 vim.wo.scrolloff=4
 vim.wo.sidescrolloff=5
end
for _,name in ipairs({'TermEnter','TermLeave'}) do
 vim.api.nvim_create_autocmd(name,{callback=function(ev) table.insert(events,ev.event) end})
end
_G.open('left')
vim.cmd('vnew')
_G.open('right')
vim.keymap.set('t','L',function() mark=mark+1 end)
vim.keymap.set('t','C','<Cmd>let g:cmdseen=1<CR>')
vim.keymap.set('t','N','<Nop>')
]])
local function mode(m)
  assert(vim.wait(2500, function()
    return run('return vim.fn.mode()') == m
  end))
end
local function sample(label)
  local state = run([[
  local windows={}
  for _,win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
   local o=vim.wo[win];windows[#windows+1]={o.cursorline,o.cursorlineopt,o.cursorcolumn,o.scrolloff,o.sidescrolloff}
  end
  return {vim.fn.mode(),windows,inputs,events,mark,vim.g.cmdseen or 0}
 ]])
  results[#results + 1] = { label, state }
end
sample('before enter')
api.nvim_chan_send(job, 'i')
mode('t')
sample('terminal window options')
api.nvim_chan_send(job, 'LCNq')
assert(vim.wait(2500, function()
  return run('return #inputs>=1 and mark==1 and vim.g.cmdseen==1')
end))
sample('Lua, command, no-op and text mappings')
run([[vim.cmd('wincmd w')]])
api.nvim_chan_send(job, 'z')
assert(vim.wait(2500, function()
  return run("return #inputs>1 and inputs[#inputs][1]=='left'")
end))
sample('focus switched between terminals')
api.nvim_chan_send(job, '\028\014')
mode('n')
sample('normal window options restored')
api.nvim_chan_send(job, 'i')
mode('t')
api.nvim_chan_send(job, '\028\015g_')
mode('t')
api.nvim_chan_send(job, 'p')
assert(vim.wait(2500, function()
  return run("return inputs[#inputs][2]=='70'")
end))
sample('one normal command and return')
run([[vim.cmd.stopinsert()]])
mode('n')
sample('stopinsert')
vim.rpcnotify(rpc, 'nvim_command', 'qa!')
assert(fn.jobwait({ job }, 5000)[1] == 0)
fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
