-- Frozen FLASH, 120x40 RGB virtual UI; child timings and controller RPC timing.
local uv = vim.uv
local function ms(t) return (uv.hrtime()-t)/1e6 end
local child
local ok, result = xpcall(function()
  local started = uv.hrtime()
  child = vim.fn.jobstart({vim.env.E2E_EDITOR, '--embed', '-N', '-u', vim.env.E2E_INIT, '-i', 'NONE', vim.env.E2E_FIXTURE}, {rpc=true, cwd=vim.env.E2E_PROJECT})
  assert(child>0, 'child launch failed')
  local function lua(code, args) return vim.rpcrequest(child, 'nvim_exec_lua', code, args or {}) end
  vim.rpcrequest(child, 'nvim_ui_attach', 120, 40, {rgb=true})
  lua("vim.cmd('redraw!'); assert(package.loaded.state, 'FLASH not loaded')")
  local m = {startup_virtual_ui_ms=ms(started)}
  vim.wait(500, function() return false end, 10)
  local before = lua([[return {rss=vim.uv.resident_set_memory()/1024/1024, lines=vim.api.nvim_buf_line_count(0), theme=vim.g.colors_name, restricted=vim.b.nopack_large_file or vim.b.large_file or 0, lsp_clients=#vim.lsp.get_clients()}]])
  for k,v in pairs(before) do m[k]=v end
  m.settled_startup_rss_mib=m.rss;m.rss=nil
  local burst = lua([[
    local function ms(t) return (vim.uv.hrtime()-t)/1e6 end
    local m={};local t=vim.uv.hrtime()
    for i=1,600 do vim.api.nvim_win_set_cursor(0,{i,0});vim.cmd('doautocmd <nomodeline> CursorMoved');vim.cmd('redraw!') end
    m.cursor_600_ms=ms(t);t=vim.uv.hrtime()
    for i=1,100 do vim.api.nvim_buf_set_lines(0,i,i+1,false,{'-- benchmark edit '..i});vim.cmd('doautocmd <nomodeline> TextChanged');vim.cmd('redraw!') end
    m.edits_100_ms=ms(t);vim.cmd('vsplit');t=vim.uv.hrtime()
    for _=1,200 do vim.cmd('wincmd w');vim.cmd('redraw!') end
    m.switches_200_ms=ms(t);return m
  ]])
  for k,v in pairs(burst) do m[k]=v end
  local t=uv.hrtime()
  for i=601,700 do lua("vim.api.nvim_win_set_cursor(0,{...,0});vim.cmd('doautocmd <nomodeline> CursorMoved');vim.cmd('redraw!')", {i}) end
  m.rpc_cursor_100_ms=ms(t)
  vim.wait(500,function() return false end,10)
  local final=lua([[
    local function cpu(r) return r.utime.sec*1000+r.utime.usec/1000+r.stime.sec*1000+r.stime.usec/1000 end
    local t=vim.uv.hrtime();local a=cpu(vim.uv.getrusage());vim.wait(1000,function() return false end,10);local elapsed=(vim.uv.hrtime()-t)/1e6
    local m={idle_cpu_1s_ms=cpu(vim.uv.getrusage())-a,idle_interval_ms=elapsed,post_workload_rss_mib=vim.uv.resident_set_memory()/1024/1024,errmsg=vim.v.errmsg,final_cursor=vim.api.nvim_win_get_cursor(0)[1],windows=#vim.api.nvim_list_wins(),lsp_clients=#vim.lsp.get_clients()}
    for i=1,100 do assert(vim.api.nvim_buf_get_lines(0,i,i+1,false)[1]=='-- benchmark edit '..i,'edit mismatch') end
    assert(m.errmsg=='' and m.final_cursor==700 and m.windows==2 and m.lsp_clients==0,'validation failed')
    m.edits_valid=true;return m
  ]])
  for k,v in pairs(final) do m[k]=v end
  vim.rpcnotify(child,'nvim_command','qa!')
  assert(vim.fn.jobwait({child},5000)[1]==0,'child exit failed')
  return m
end, debug.traceback)
if not ok then if child then pcall(vim.fn.jobstop,child) end;error(result) end
vim.fn.writefile({vim.json.encode(result)},vim.env.BENCH_RESULT)
