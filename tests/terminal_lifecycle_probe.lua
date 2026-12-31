-- Exercise terminal ownership through internal buffers and a real PTY process.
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
 _G.records={}
 _G.events={}
 vim.api.nvim_create_autocmd('TermOpen',{callback=function(ev)
   table.insert(events,{'open',vim.bo[ev.buf].buftype})
   vim.bo[ev.buf].scrollback=7
 end})
 vim.api.nvim_create_autocmd('TermClose',{callback=function(ev)
   table.insert(events,{'close',vim.v.event.status,ev.data.pos})
 end})
 vim.o.termguicolors=true
 vim.g.terminal_color_2='#123456'
]])
for _, color in ipairs({ '#abcdef', false, 42, { 42 }, '' }) do
  run(
    [[
    local color=...
    vim.cmd.enew({bang=true})
    _G.b=vim.api.nvim_get_current_buf()
    vim.b[b].terminal_color_2=color or nil
    vim.wo.scrollbind=true
    vim.wo.cursorbind=true
    vim.api.nvim_buf_set_lines(b,0,-1,true,{'','',''})
    _G.ch=vim.api.nvim_open_term(b,{})
    table.insert(records,{'attached',vim.bo[b].buftype,vim.bo[b].scrollback,vim.wo.scrollbind,
      vim.wo.cursorbind,vim.api.nvim_win_get_cursor(0),vim.api.nvim_buf_get_lines(b,0,1,true)})
    vim.api.nvim_chan_send(ch,'\027[32mG\027[0m')
  ]],
    color
  )
  assert(vim.wait(3000, function()
    return run('return table.concat(vim.api.nvim_buf_get_lines(b,0,-1,true))') == 'G'
  end))
  run([[
    vim.cmd.redraw()
    local row=vim.fn.search('G','nw')
    local cell=vim.api.nvim__inspect_cell(1,row-1,0)
    table.insert(records,{'palette',cell[1],cell[2].foreground or 0})
    vim.api.nvim_buf_delete(b,{force=true})
  ]])
end
run([[
 table.insert(records,{'internal events',events})
 _G.events={}
 vim.cmd.enew({bang=true})
 _G.b=vim.api.nvim_get_current_buf()
 local cmd=vim.fn.has('win32')==1 and {'cmd.exe','/c','echo child & exit /b 7'}
   or {'sh','-c','printf "child\\n"; exit 7'}
 assert(vim.fn.jobstart(cmd,{term=true})>0)
]])
assert(vim.wait(5000, function()
  return run('return #events') >= 2
end))
local rows = run([[
 table.insert(records,{'exited',events,vim.api.nvim_buf_get_lines(b,0,1,true)})
 vim.api.nvim_buf_delete(b,{force=true})
 table.insert(records,{'wiped',vim.api.nvim_buf_is_valid(b),#events})
 _G.events={}
 vim.cmd.enew({bang=true})
 _G.b=vim.api.nvim_get_current_buf()
 vim.api.nvim_create_autocmd('TermOpen',{buffer=b,once=true,callback=function() vim.api.nvim_buf_delete(b,{force=true}) end})
 pcall(vim.api.nvim_open_term,b,{})
 table.insert(records,{'wiped from TermOpen',vim.api.nvim_buf_is_valid(b),events})
 return records
]])
vim.rpcnotify(rpc, 'nvim_command', 'qa!')
assert(fn.jobwait({ job }, 5000)[1] == 0)
fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
