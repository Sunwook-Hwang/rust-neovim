-- Capture the editor's decoded keycodes after exact byte sequences are sent to its PTY.
local socket = vim.fn.tempname()
local job = vim.fn.jobstart({ vim.v.progpath, '-u', 'NONE', '-i', 'NONE', '--listen', socket }, {
  pty = true, width = 80, height = 24, env = { TERM = 'xterm-256color', COLORTERM = 'truecolor' },
})
assert(job > 0)
local rpc
assert(vim.wait(5000, function()
  local ok, channel = pcall(vim.fn.sockconnect, 'pipe', socket, { rpc = true })
  if ok and channel > 0 then rpc = channel return true end
end), 'child editor did not accept RPC')
local function exec(code) return vim.rpcrequest(rpc, 'nvim_exec_lua', code, {}) end
exec([[
  vim.o.mouse = 'a'
  _G.records, _G.batch = {}, {}
  vim.on_key(function(key, typed)
    if typed == '!' then
      table.insert(_G.records, _G.batch)
      _G.batch = {}
    elseif typed ~= '' then
      table.insert(_G.batch, { vim.text.hexencode(key), vim.text.hexencode(typed) })
    end
    return ''
  end)
]])

local sequences = { '<', '<lt>', 'é', '한', '麵', '🙂', vim.fn.nr2char(0xe00e) }
for _, code in ipairs({ 74, 76, 106, 0x754c, 57364, 57376, 57399, 57409, 57427, 57430 }) do
  for bits = 0, 63 do
    sequences[#sequences + 1] = ('\027[%d;%du'):format(code, bits + 1)
  end
end
for _, button in ipairs({ 0, 1, 2, 3, 32, 33, 34, 64, 65, 66, 67, 128, 129 }) do
  for _, mods in ipairs({ 0, 4, 8, 16, 28 }) do
    for _, ending in ipairs({ 'M', 'm' }) do
      sequences[#sequences + 1] = ('\027[<%d;4;3%s'):format(button + mods, ending)
    end
  end
end
-- Keep bursts below the PTY input queue and wait for the final delimiter.
for i = 1, #sequences, 32 do
  local stop = math.min(i + 31, #sequences)
  vim.api.nvim_chan_send(job, table.concat(sequences, '!', i, stop) .. '!')
  assert(vim.wait(5000, function() return exec('return #_G.records') >= stop end), i)
end
local records = exec('return _G.records')
assert(#records == #sequences and #records[1] == 1 and #records[2] == 4)
vim.rpcnotify(rpc, 'nvim_command', 'qa!')
assert(vim.fn.jobwait({ job }, 5000)[1] == 0)
vim.fn.writefile({ vim.json.encode(records) }, assert(vim.env.REOVIM_REPORT))
