-- Attribution probe: actual editor flows, no external LSP server latency.
local child
local ok, result = xpcall(function()
  child = vim.fn.jobstart({vim.env.E2E_EDITOR, '--embed', '-N', '-u', vim.env.E2E_INIT, '-i', 'NONE', vim.env.E2E_FIXTURE}, {rpc=true, cwd=vim.env.E2E_PROJECT})
  assert(child > 0)
  local function lua(code, args) return vim.rpcrequest(child, 'nvim_exec_lua', code, args or {}) end
  vim.rpcrequest(child, 'nvim_ui_attach', 120, 40, {rgb=true})
  lua("vim.cmd('redraw!');assert(package.loaded.state)")
  vim.wait(500, function() return false end, 10)
  local data = lua([[
    local sample, phase, prep = ...
    local uv = vim.uv
    local function ms(t) return (uv.hrtime()-t)/1e6 end
    local function cpu() local r=uv.getrusage();return r.utime.sec*1000+r.utime.usec/1000+r.stime.sec*1000+r.stime.usec/1000 end
    local m={diagnostics={},timers={},render={},lsp_clients=#vim.lsp.get_clients()}
    assert(m.lsp_clients==0)
    local ns=vim.api.nvim_create_namespace('round29-attribution')
    local count_lines=vim.api.nvim_buf_line_count(0)
    m.prep=prep;m.lua_kib_before_prep=collectgarbage('count')
    if prep ~= 'fresh' then
      local entries={};for i=1,64 do entries[i]={lnum=i-1,col=0,end_lnum=i-1,end_col=1,severity=1,message='diagnostic message'}end
      for _=1,20 do vim.diagnostic.set(ns,0,entries);vim.diagnostic.reset(ns,0);vim.cmd('redraw!')end
    end
    if prep=='diagnostic_gc' then collectgarbage('collect')end
    m.lua_kib_after_prep=collectgarbage('count');m.jit_enabled=jit.status()
    if phase ~= "timer_only" then
    for _, enabled in ipairs(sample%2==0 and {true,false} or {false,true}) do
      vim.diagnostic.config({virtual_text=enabled,signs=enabled,underline=enabled,virtual_lines=false,update_in_insert=false},ns)
      for _, count in ipairs({0,1,8,64,1024}) do
        for _, message in ipairs({'benchmark message','한글 é 진단'}) do
          local entries={}
          for i=1,count do entries[i]={lnum=(i-1)%count_lines,col=0,end_lnum=(i-1)%count_lines,end_col=1,severity=vim.diagnostic.severity.ERROR,message=message,source='probe'} end
          local sums={set_ms=0,set_redraw_ms=0,reset_ms=0,reset_redraw_ms=0,cpu_ms=0}
          -- Warmup and array construction are excluded; set includes production validation/copy/handlers.
          vim.diagnostic.set(ns,0,entries);vim.diagnostic.reset(ns,0);vim.cmd('redraw!')
          local a=cpu()
          for _=1,20 do
            local t=uv.hrtime();vim.diagnostic.set(ns,0,entries);sums.set_ms=sums.set_ms+ms(t)
            t=uv.hrtime();vim.cmd('redraw!');sums.set_redraw_ms=sums.set_redraw_ms+ms(t)
            assert(#vim.diagnostic.get(0,{namespace=ns})==count)
            t=uv.hrtime();vim.diagnostic.reset(ns,0);sums.reset_ms=sums.reset_ms+ms(t)
            t=uv.hrtime();vim.cmd('redraw!');sums.reset_redraw_ms=sums.reset_redraw_ms+ms(t)
            assert(#vim.diagnostic.get(0,{namespace=ns})==0)
          end
          sums.cpu_ms=cpu()-a;sums.count=count;sums.display=enabled;sums.message=message;sums.iterations=20
          table.insert(m.diagnostics,sums)
        end
      end
    end
    end
    if phase ~= "diagnostic_only" then
    for _, redraw in ipairs({false,true}) do
      local done=0;local callback_ms=0;local intervals={};local previous=uv.hrtime()
      local timer=uv.new_timer();local a=cpu();local t=uv.hrtime()
      timer:start(1,1,vim.schedule_wrap(function()
        if done>=100 then return end
        local started=uv.hrtime();intervals[#intervals+1]=ms(previous);previous=started
        done=done+1
        vim.api.nvim_win_set_cursor(0,{done,0});vim.cmd('doautocmd <nomodeline> CursorMoved')
        if redraw then vim.cmd('redraw!') end
        callback_ms=callback_ms+ms(started)
        if done==100 then timer:stop();timer:close() end
      end))
      local completed=vim.wait(10000,function()return done==100 end,1)
      if not completed then timer:stop();timer:close() end
      assert(completed,'timer timeout')
      local wall_ms=ms(t);local cpu_ms=cpu()-a
      table.insert(m.timers,{redraw=redraw,steps=done,wall_ms=wall_ms,cpu_ms=cpu_ms,callback_inclusive_ms=callback_ms,intervals_ms=intervals,poll_ms=1,timer_repeat_ms=1})
    end
    end
    if phase == "all" then
    local original=vim.bo.syntax
    local variants=sample%2==0 and {'default','syntax_off','default_repeat'} or {'syntax_off','default','default_repeat'}
    for _, variant in ipairs(variants) do
      vim.bo.syntax=variant=='syntax_off' and '' or original
      vim.cmd('redraw!')
      local a=cpu();local t=uv.hrtime()
      for i=1,600 do vim.api.nvim_win_set_cursor(0,{i,0});vim.cmd('doautocmd <nomodeline> CursorMoved');vim.cmd('redraw!') end
      table.insert(m.render,{variant=variant,wall_ms=ms(t),cpu_ms=cpu()-a,syntax=vim.bo.syntax,cursorline=vim.wo.cursorline,cursorcolumn=vim.wo.cursorcolumn,steps=600,treesitter_active=vim.treesitter.highlighter.active[vim.api.nvim_get_current_buf()]~=nil})
    end
    vim.bo.syntax=original
    end
    m.errmsg=vim.v.errmsg;m.lines=vim.api.nvim_buf_line_count(0);m.valid=m.errmsg==''
    assert(m.valid,m.errmsg)
    return m
  ]],{tonumber(vim.env.BENCH_SAMPLE),vim.env.PROBE_PHASE or "all",vim.env.PROBE_PREP or "fresh"})
  vim.rpcnotify(child,'nvim_command','qa!')
  assert(vim.fn.jobwait({child},5000)[1]==0)
  return data
end,debug.traceback)
if not ok then if child then pcall(vim.fn.jobstop,child) end;error(result) end
vim.fn.writefile({vim.json.encode(result)},vim.env.BENCH_RESULT)
