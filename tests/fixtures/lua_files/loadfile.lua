-- A `loadfile` that the user has put in place of LuaJIT's gets every file.
local log = {}
local function wrap()
  local f = loadfile
  loadfile = function(p, ...)
    log[#log + 1] = tostring(p):gsub('^.*/runtime/', '')
    return f(p, ...)
  end
end
E.early = wrap
function C.early()
  put(log)
  log = {}
  require('vim.version')
  require('vim.lsp.util')
  vim.cmd('runtime plugin/osc52.lua')
  pcall(vim.cmd, 'runtime ftplugin/lua.lua')
  put(log)
  log = {}
  vim.loader.enable()
  put(loadfile ~= nil)
  require('vim.lsp.buf')
  require('vim.lsp.log')
  pcall(vim.cmd, 'runtime ftplugin/query.lua')
  put(log)
end
function C.late()
  vim.loader.enable()
  wrap()
  require('vim.lsp.buf')
  pcall(vim.cmd, 'runtime ftplugin/query.lua')
  put(log)
end
function C.replaced()
  loadfile = function(p)
    return nil, 'no ' .. p:gsub('^.*/runtime/', '')
  end
  put(pcall(require, 'vim.lsp.buf'))
  put(pcall(vim.cmd, 'runtime ftplugin/query.lua'))
  loadfile = nil
  put(pcall(require, 'vim.lsp.log'))
  put(pcall(vim.cmd, 'runtime ftplugin/lua.lua'))
end
