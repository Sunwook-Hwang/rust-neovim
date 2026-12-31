-- Preserve upstream assertions while using its existing stdio RPC transport.
-- The test-ID --listen argument is only an auxiliary named server for logging.
-- Explicit listener arguments supplied by a test remain unchanged.
dofile(assert(os.getenv('REOVIM_UPSTREAM_ROOT')) .. '/test/functional/preload.lua')
local n = require('test.functional.testnvim')()
local new_argv = n._new_argv
n._new_argv = function(...)
  local args, env, io_extra = new_argv(...)
  for index = #args - 1, 1, -1 do
    if args[index] == '--listen' and args[index + 1] == _G._nvim_test_id then
      table.remove(args, index + 1)
      table.remove(args, index)
    end
  end
  -- Upstream functional specs assume default appname "nvim" while rvi defaults
  -- to "rvim" (#739). When a spec passes `env = { ... }`, `testnvim._new_argv`
  -- builds a fresh env list from a fixed whitelist that omits `NVIM_APPNAME`.
  -- Propagate the runner's `NVIM_APPNAME` unless the spec explicitly overrides it.
  if env ~= nil then
    local has_appname = false
    for _, entry in ipairs(env) do
      if entry:sub(1, 13) == 'NVIM_APPNAME=' then
        has_appname = true
        break
      end
    end
    if not has_appname then
      local appname = os.getenv('NVIM_APPNAME')
      if appname and appname ~= '' then
        env[#env + 1] = 'NVIM_APPNAME=' .. appname
      end
    end
  end
  return args, env, io_extra
end
