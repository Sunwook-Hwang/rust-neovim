-- Set the PTY's VERASE before launching Nvim and answer its startup and shutdown DA1 requests.
local results = {}
for i, erase in ipairs({'^H', '^?'}) do
  local socket, output = vim.fn.tempname(), ''
  local responses = 0
  local args = {vim.v.progpath, '-u', 'NONE', '-i', 'NONE', '--listen', socket}
  if vim.fn.has('unix') ~= 0 then
    local invoke = {'sh', '-c', 'stty erase "$1" && shift && exec "$@"', 'sh', erase}
    for _, a in ipairs(args) do invoke[#invoke+1] = a end
    args = invoke
  end
  local job = vim.fn.jobstart(args, {
    pty=true, width=49, height=11, env={TERM='xterm-256color'},
    on_stdout=function(id, lines)
      output = output .. table.concat(lines, '\n')
      while true do
        local first, last = output:find('\027[c',1,true)
        if not first then break end
        output = output:sub(last+1)
        responses = responses+1
        vim.api.nvim_chan_send(id, '\027[?1;2c')
      end
    end,
  })
  assert(job > 0)
  local rpc
  assert(vim.wait(5000,function()
    local ok, ch = pcall(vim.fn.sockconnect, 'pipe', socket, {rpc=true})
    if ok and ch>0 then rpc=ch return true end
  end))
  local function exec(code) return vim.rpcrequest(rpc,'nvim_exec_lua',code,{}) end
  exec([[
    _G.keys = {}
    vim.on_key(function(_, typed)
      if typed ~= '' then table.insert(_G.keys, vim.text.hexencode(typed)) end
      return ''
    end)
  ]])
  vim.api.nvim_chan_send(job,'\008\127\027[3~x')
  assert(vim.wait(3000,function() return exec('return #_G.keys == 4') end))
  results[#results+1] = exec('return {_G.keys,vim.o.columns,vim.o.lines}')
  vim.fn.jobresize(job, 61, 15)
  assert(vim.wait(3000,function() return exec('return vim.o.columns == 61 and vim.o.lines == 15') end))
  vim.rpcnotify(rpc,'nvim_command',i==1 and 'qa!' or '23cq!')
  local code = vim.fn.jobwait({job},6000)[1]
  assert(code==(i==1 and 0 or 23))
  assert(responses>=2)
  results[#results+1] = {code,responses}
end
vim.fn.writefile({vim.json.encode(results)},assert(vim.env.REOVIM_REPORT))
