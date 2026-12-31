-- Function contracts for the actual channel/process/callback owners; no redraw or timing.
local rows = {}
local function record(name, fn)
  local ok, result = pcall(fn)
  rows[#rows + 1] = {name, ok, result}
end
local function drain()
  vim.wait(30, function() return false end, 1)
end
local function info(id)
  local result = vim.api.nvim_get_chan_info(id)
  result.id = nil
  if result.pty then result.pty = '<pty>' end
  return result
end
for _,payload in ipairs({'', 'x', 'one\ntwo\n', 'a\000b\n', '한🙂é\n', string.rep('x', 8193)}) do
  for _,buffered in ipairs({false, true}) do
    record('pipe '..#payload..' '..tostring(buffered), function()
      local output, errors, exits = {}, {}, {}
      local opts = {
        stdout_buffered = buffered, stderr_buffered = buffered,
        on_stdout = function(_, data, kind) output[#output + 1] = {kind, data} end,
        on_stderr = function(_, data, kind) errors[#errors + 1] = {kind, data} end,
        on_exit = function(_, status, kind) exits[#exits + 1] = {kind, status} end,
      }
      local id = vim.fn.jobstart({'/bin/sh', '-c', 'cat; printf err >&2; exit 7'}, opts)
      assert(id > 0)
      assert(vim.fn.chansend(id, payload) == #payload)
      vim.fn.chanclose(id, 'stdin')
      local status = vim.fn.jobwait({id}, 5000)
      drain()
      -- Pipe chunk boundaries can differ; the byte and EOF contract cannot.
      local function bytes(events)
        local result, eof = '', 0
        for _,event in ipairs(events) do
          if #event[2] == 1 and event[2][1] == '' then eof = eof + 1
          else result = result..table.concat(event[2], '\n') end
        end
        return {result, eof}
      end
      assert(status[1] == 7 and #exits == 1)
      return {status, bytes(output), bytes(errors), exits}
    end)
  end
end
for index = 1, 12 do
  record('buffered dict '..index, function()
    local opts = {stdout_buffered = true, stderr_buffered = true}
    vim.g.reovim_channel_options = opts
    local id = vim.fn.eval([[jobstart(['/bin/sh', '-c', 'printf "a\nb\n"; printf "z\n" >&2'], g:reovim_channel_options)]])
    assert(id > 0)
    local status = vim.fn.jobwait({id}, 5000)
    drain()
    opts = vim.g.reovim_channel_options
    assert(opts.stdout and opts.stderr)
    return {status, opts.stdout, opts.stderr}
  end)
end
record('reader callback reentry', function()
  local second, output, exit = nil, {}, {}
  local id = vim.fn.jobstart({'/bin/sh', '-c', 'printf parent'}, {
    stdout_buffered = true,
    on_stdout = function(_, data)
      output[#output + 1] = data
      second = vim.fn.jobstart({'/bin/sh', '-c', 'exit 4'})
      assert(second > 0)
      assert(vim.fn.jobwait({second}, 5000)[1] == 4)
    end,
    on_exit = function(_, status) exit[#exit + 1] = status end,
  })
  local status = vim.fn.jobwait({id}, 5000)
  drain()
  assert(second and #exit == 1)
  return {status, output, exit}
end)
for _,part in ipairs({'stdin', 'stdout', 'stderr', 'rpc', 'all', 'bogus'}) do
  record('close '..part, function()
    local id = vim.fn.jobstart({'/bin/sh', '-c', 'sleep 30'})
    assert(id > 0)
    local before = info(id)
    local ok, result = pcall(vim.fn.chanclose, id, part)
    vim.fn.jobstop(id)
    vim.fn.jobwait({id}, 5000)
    drain()
    return {before, ok, result}
  end)
end
record('spawn failure cleanup', function()
  local ok, result = pcall(vim.fn.jobstart, {'/path/not/a/real/executable'})
  local id = vim.fn.jobstart({'/bin/sh', '-c', 'exit 0'})
  assert(id > 0)
  return {ok, result, vim.fn.jobwait({id}, 5000)}
end)
record('pty lifecycle', function()
  local id = vim.fn.jobstart({'/bin/sh', '-c', 'printf pty; exit 3'}, {pty = true})
  assert(id > 0)
  local before = info(id)
  vim.fn.jobresize(id, 23, 11)
  local status = vim.fn.jobwait({id}, 5000)
  drain()
  return {before, status}
end)
record('terminal lifecycle', function()
  vim.cmd('enew')
  local id = vim.fn.jobstart({'/bin/sh', '-c', 'printf terminal; exit 2'}, {term = true})
  assert(id > 0)
  vim.fn.jobresize(id, 31, 9)
  local status = vim.fn.jobwait({id}, 5000)
  drain()
  local result = {status, vim.bo.channel == id, vim.b.terminal_job_id == id}
  vim.cmd('enew!')
  return result
end)
record('local RPC lifecycle', function()
  local address = vim.fn.serverstart(vim.env.REOVIM_FIXTURE..'/rpc')
  local id = vim.fn.sockconnect('pipe', address, {rpc = true})
  assert(id > 0)
  local before = info(id)
  local response = vim.rpcrequest(id, 'nvim_eval', '6*7')
  assert(response == 42)
  vim.fn.chanclose(id)
  drain()
  vim.fn.serverstop(address)
  return {before, response}
end)
record('embedded child RPC and stdio', function()
  local id = vim.fn.jobstart({vim.v.progpath, '--embed', '--headless', '-u', 'NONE', '-i', 'NONE', '--noplugin'}, {rpc = true})
  assert(id > 0)
  local before = info(id)
  -- The executable path differs between Native and Rust; preserve the arguments.
  before.argv[1] = '<nvim>'
  local response = vim.rpcrequest(id, 'nvim_eval', '7*6')
  local channels = vim.rpcrequest(id, 'nvim_list_chans')
  assert(response == 42)
  vim.fn.jobstop(id)
  local status = vim.fn.jobwait({id}, 5000)
  drain()
  return {before, response, channels, status[1] < 0 or status[1] >= 128}
end)
record('accepted external RPC connection', function()
  local address = vim.fn.serverstart(vim.env.REOVIM_FIXTURE..'/external')
  local output, status = {}, nil
  local client = [[
import socket,sys
s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM)
s.connect(sys.argv[1])
s.sendall(b'\x94\x00\x4d\xa9nvim_eval\x91\xa36*7')
response=b''
while len(response)<5:
 chunk=s.recv(5-len(response))
 assert chunk
 response+=chunk
assert response==b'\x94\x01\x4d\xc0\x2a',response
s.close()
print(42)
]]
  local id = vim.fn.jobstart({'/usr/bin/python3', '-c', client, address}, {
    stdout_buffered = true,
    on_stdout = function(_, data) output = data end,
    on_exit = function(_, value) status = value end,
  })
  assert(id > 0)
  assert(vim.wait(5000, function() return status ~= nil end, 1))
  assert(status == 0 and output[1] == '42')
  drain()
  vim.fn.serverstop(address)
  return {status, output}
end)
record('channel info autocmd and restored event', function()
  local events = {}
  local group = vim.api.nvim_create_augroup('ReovimChannelContract', {clear = true})
  vim.api.nvim_create_autocmd({'ChanOpen', 'ChanInfo'}, {
    group = group,
    callback = function(event)
      local channel = vim.deepcopy(vim.v.event.info)
      channel.id = nil
      events[#events + 1] = {event.event, channel}
    end,
  })
  local address = vim.fn.serverstart(vim.env.REOVIM_FIXTURE..'/info')
  local id = vim.fn.sockconnect('pipe', address, {rpc = true})
  drain()
  vim.rpcrequest(id, 'nvim_set_client_info', 'fixture', {}, 'plugin', {}, {})
  drain()
  vim.fn.chanclose(id)
  drain()
  vim.fn.serverstop(address)
  vim.api.nvim_del_augroup_by_id(group)
  assert(#events == 2 and events[1][1] == 'ChanOpen' and events[2][1] == 'ChanInfo')
  assert(next(vim.v.event) == nil)
  return events
end)
record('missing channel contracts', function()
  local ok, err = pcall(vim.fn.chansend, 999999, 'x')
  local close_ok, close_err = pcall(vim.fn.chanclose, 999999)
  return {vim.api.nvim_get_chan_info(999999), ok, err, close_ok, close_err}
end)
for _,row in ipairs(rows) do assert(row[2], row[1]..': '..tostring(row[3])) end
local file = assert(io.open(vim.env.REOVIM_REPORT, 'wb'))
file:write(vim.json.encode(rows));file:close()
vim.cmd('qa!')
