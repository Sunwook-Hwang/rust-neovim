local socket = vim.fn.tempname()
local job = vim.fn.jobstart({ vim.v.progpath, '-u', 'NONE', '-i', 'NONE', '--listen', socket }, {
  pty = true, width = 80, height = 24, env = { TERM = 'xterm-256color' },
})
assert(job > 0)
local rpc
assert(vim.wait(5000, function()
  local ok, channel = pcall(vim.fn.sockconnect, 'pipe', socket, { rpc = true })
  if ok and channel > 0 then rpc = channel return true end
end))
local function exec(code) return vim.rpcrequest(rpc, 'nvim_exec_lua', code, {}) end
exec([[
  _G.phases, _G.focus, _G.keys, _G.replies = {}, {}, {}, {}
  vim.o.ttimeout, vim.o.ttimeoutlen = true, 5000
  function _G.has_paste(text)
    for _, p in ipairs(_G.phases) do if p[2]:find(text, 1, true) then return true end end
    return false
  end
  vim.paste = function(lines, phase)
    table.insert(_G.phases, {phase, table.concat(lines, '\n')})
    return true
  end
  vim.api.nvim_create_autocmd({'FocusGained','FocusLost'}, {callback=function(ev)
    table.insert(_G.focus, ev.event)
  end})
  vim.api.nvim_create_autocmd('TermResponse', {callback=function(ev)
    table.insert(_G.replies, vim.text.hexencode(ev.data.sequence))
  end})
  vim.on_key(function(_, typed)
    if typed ~= '' then table.insert(_G.keys, vim.text.hexencode(typed)) end
    return ''
  end)
]])
local function send(s) vim.api.nvim_chan_send(job, s) end
local function await(test)
  if not vim.wait(2500, function() return exec('return ' .. test) end) then
    error(test .. ': ' .. vim.inspect(exec('return {_G.phases, _G.keys, _G.focus, _G.replies}')))
  end
end
local start, finish = '\027[200~', '\027[201~'
local results = {}
for cut = 1, #start - 1 do
  exec('_G.phases, _G.keys = {}, {}')
  send('a' .. start:sub(1, cut))
  send(start:sub(cut + 1) .. 'α')
  await('_G.has_paste("α")')
  send(start .. 'β')
  await('_G.has_paste("β")')
  send(finish:sub(1, cut))
  send(finish:sub(cut + 1) .. finish .. 'b')
  await('#_G.keys == 2 and _G.phases[#_G.phases][1] == 3')
  results[#results + 1] = exec([[
    local chunks = {}
    for _, p in ipairs(_G.phases) do if p[2] ~= '' or p[1] ~= 2 then chunks[#chunks+1] = p end end
    return {chunks, _G.keys}
  ]])
end
for _, data in ipairs({ '', 'a\r\nb', '표<lt>', '\027[unknown' }) do
  exec('_G.phases, _G.keys = {}, {}')
  send(start .. data .. finish .. 'x')
  await('#_G.keys == 1 and #_G.phases >= 1')
  results[#results + 1] = exec('return {_G.phases, _G.keys}')
end
send('\027[O')
await('_G.focus[#_G.focus] == "FocusLost"')
send('\027[I')
await('_G.focus[#_G.focus] == "FocusGained"')
results[#results + 1] = exec('return {_G.focus[#_G.focus-1], _G.focus[#_G.focus]}')

-- Grow libtermkey for a single long OSC, then decode a short sequence.
send('\027]777;' .. ('z'):rep(1300) .. '\027\\')
await('#_G.replies > 0')
results[#results + 1] = exec('return _G.replies[#_G.replies]')
-- Fence each group with an OSC so earlier replies and resize events have arrived.
local esc, st = '\027', '\027\\'
for i, block in ipairs({
  ']777;α' .. st .. esc .. '_G;img' .. st,
  'P1$r4:3m' .. st .. esc .. 'P1$r0;4:3m' .. st .. esc .. 'P0$r' .. st,
  '[?1;2;4c' .. esc .. '[?c' .. esc .. '[?64;;2:3c',
  '[0n' .. esc .. '[?42n' .. esc .. '[?997;1n' .. esc .. '[?997;2n',
  '[?1u' .. esc .. '[?2026;1$y',
  '[48;25;81;480;640t' .. esc .. '[48;40;99t',
  '[?' .. ('1;'):rep(17) .. '2c',
}) do
  exec('_G.replies = {}')
  local marker = esc .. ']777;end-' .. i
  send(esc .. block .. marker .. st)
  await('_G.replies[#_G.replies] == "' .. vim.text.hexencode(marker) .. '"')
  results[#results + 1] = exec('return {_G.replies, vim.o.lines, vim.o.columns}')
end
vim.rpcnotify(rpc, 'nvim_command', 'qa!')
assert(vim.fn.jobwait({ job }, 5000)[1] == 0)
vim.fn.writefile({vim.json.encode(results)}, assert(vim.env.REOVIM_REPORT))
