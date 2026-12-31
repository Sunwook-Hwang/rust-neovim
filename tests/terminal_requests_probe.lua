-- Compare terminal requests, title fragments and an in-memory clipboard provider.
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
 _G.records={}; _G.copied={}
 vim.cmd('silent! autocmd! nvim.terminal TermRequest')
 vim.api.nvim_create_autocmd('TermRequest',{buffer=0,callback=function(ev)
  local d=ev.data
  _G.records[#_G.records+1]={d.sequence,d.cursor,d.terminator,vim.v.termrequest}
 end})
 vim.g.clipboard={name='test',copy={
 ['+']=function(lines,rt) _G.copied[#_G.copied+1]={'+',lines,rt} end,
 ['*']=function(lines,rt) _G.copied[#_G.copied+1]={'*',lines,rt} end},
 paste={['+']=function()return {{},'v'}end,['*']=function()return {{},'v'}end}}
]])
local function send(s)
  run('vim.api.nvim_chan_send(_G.chan,...)', s)
end
local esc = string.char(27)
local st = esc .. '\\'
local groups = {
  { esc .. ']777;one', string.char(7) },
  { esc .. ']777;two', st },
  { esc .. 'P+q5443', st },
  { esc .. '_fragment', 'ed payload', st },
  { esc .. ']8;id=1;https://example.test/x', st, 'LINK', esc .. ']8;;', st },
  { esc .. ']8;invalid', st },
  { string.rep('lots\r\n', 25), esc .. ']777;after scroll', string.char(7) },
  { esc .. ']2;test', st },
  { esc .. ']2;frag', string.rep('part', 400), 'done', string.char(7) },
  { esc .. ']52;c;', vim.base64.encode('one\ntwo\n'), st },
  { esc .. ']52;p;', vim.base64.encode('primary'), st },
}
for i, parts in ipairs(groups) do
  for _, part in ipairs(parts) do
    send(part)
  end
  local marker = esc .. ']777;end' .. i
  send(marker .. st)
  assert(vim.wait(3000, function()
    return run('return #_G.records>0 and _G.records[#_G.records][1]==...', marker)
  end))
  results[#results + 1] = run([[
  local result={_G.records,_G.copied,vim.b.term_title or ''}
  _G.records={};_G.copied={}
  return result
 ]])
end
vim.rpcnotify(rpc, 'nvim_command', 'qa!')
assert(fn.jobwait({ job }, 5000)[1] == 0)
fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
