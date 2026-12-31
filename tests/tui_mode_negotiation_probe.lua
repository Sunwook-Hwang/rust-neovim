-- Capture control sequences from an actual terminal UI and answer its capability queries.
local results = {}
local esc = '\027'
local modes = {69, 2026, 2027, 2031, 2048}
local function run(state, kitty)
  local socket, received = vim.fn.tempname(), ''
  local job = vim.fn.jobstart({vim.v.progpath, '-u', 'NONE', '-i', 'NONE', '--listen', socket}, {
    pty = true, width = 80, height = 24,
    env = {TERM = 'xterm-256color'},
    on_stdout = function(_, lines) received = received .. table.concat(lines, '\n') end,
  })
  assert(job > 0)
  local function wait_for(bytes)
    assert(vim.wait(5000, function() return received:find(bytes, 1, true) ~= nil end),
      'Missing sequence: ' .. vim.text.hexencode(bytes))
  end
  local rpc
  assert(vim.wait(5000, function()
    local ok, ch = pcall(vim.fn.sockconnect, 'pipe', socket, {rpc=true})
    if ok and ch > 0 then rpc=ch return true end
  end))
  wait_for(esc .. '[?u' .. esc .. '[c')
  local function flags(bytes, sequences)
    local found = {}
    for i, s in ipairs(sequences) do found[i] = bytes:find(s, 1, true) ~= nil end
    return found
  end
  local query = {esc .. '[?u' .. esc .. '[c', esc .. ']11;?\007' .. esc .. '[5n',
    esc .. '[0m' .. esc .. '[4:3m' .. esc .. 'P$qm' .. esc .. '\\'}
  for _, m in ipairs(modes) do query[#query+1] = esc .. '[?' .. m .. '$p' end
  results[#results+1] = flags(received,query)
  local chunks = {}
  for _, m in ipairs(modes) do chunks[#chunks+1] = esc .. '[?' .. m .. ';' .. state .. '$y' end
  if kitty then chunks[#chunks+1] = esc .. '[?1u' end
  chunks[#chunks+1] = esc .. '[?1;2c'
  vim.rpcrequest(rpc,'nvim_exec_lua',[[
    vim.api.nvim_create_autocmd('TermResponse',{callback=function(ev)
      if ev.data.sequence == '\027[?1;2c' then vim.api.nvim_ui_send('\027]777;mode-fence\007') end
    end})
  ]],{})
  received = ''
  vim.api.nvim_chan_send(job, table.concat(chunks))
  wait_for(esc .. ']777;mode-fence\007')
  -- ui_send writes directly to the terminal. Flush buffered mode changes before sampling.
  vim.rpcrequest(rpc, 'nvim_exec_lua', [[
    vim.cmd('redraw!')
    vim.api.nvim__redraw({flush = true})
    vim.api.nvim_ui_send('\027]777;mode-flushed\007')
  ]], {})
  wait_for(esc .. ']777;mode-flushed\007')
  results[#results+1] = flags(received,{esc .. '[?2027h',esc .. '[?2031h',esc .. '[?2048h',
    esc .. '[>3u', esc .. '[>4;2m'})
  if state == 2 then
    for _, style in ipairs({'block', 'ver25', 'hor20'}) do
      received = ''
      vim.rpcrequest(rpc, 'nvim_exec_lua', [[
        vim.o.guicursor = 'a:' .. ...
        vim.cmd('redraw!')
        vim.api.nvim__redraw({flush = true})
        vim.api.nvim_ui_send('\027]777;cursor-fence\007')
      ]], {style})
      local shape = ({block=2,ver25=6,hor20=4})[style]
      local fence = esc .. ']777;cursor-fence\007'
      wait_for(fence)
      local last_shape
      for observed in received:sub(1, received:find(fence, 1, true) - 1):gmatch(esc .. '%[([246]) q') do
        last_shape = tonumber(observed)
      end
      assert(last_shape == shape, 'final cursor shape for ' .. style .. ': ' .. tostring(last_shape))
      results[#results+1] = {style, last_shape}
    end
    received = ''
    vim.rpcrequest(rpc, 'nvim_exec_lua', [[
      vim.o.title = true
      vim.o.titlestring = 'TUI_STYLE_TITLE'
      vim.cmd('redraw!')
    ]], {})
    wait_for('TUI_STYLE_TITLE')
    results[#results+1] = flags(received, {esc .. '[22;0t', 'TUI_STYLE_TITLE'})
  end
  received = ''
  vim.rpcnotify(rpc,'nvim_command','qa!')
  assert(vim.fn.jobwait({job},5000)[1] == 0)
  results[#results+1] = flags(received,{esc .. '[?2027l',esc .. '[?2031l',esc .. '[?2048l',
    esc .. '[<u',esc .. '[>4;0m'})
end
for state = 0,4 do run(state, state % 2 == 0) end
vim.fn.writefile({vim.json.encode(results)},assert(vim.env.REOVIM_REPORT))
