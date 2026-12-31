-- Where a function is defined and what its errors say, line number included.
local function src(f)
  local i = debug.getinfo(f, 'Sl')
  return i.source .. ':' .. i.linedefined
end
function C.source()
  put(src(vim.lsp.buf.hover))
  put(src(vim.fs.find))
  put(src(vim.deepcopy))
  put(src(vim.loader.find))
  put(src(require('vim.treesitter.query').get))
  vim.loader.enable()
  put(src(require('vim.version').parse))
  put(package.loaders and #package.loaders)
end
function C.errors()
  put(pcall(vim.deepcopy, io.stdout))
  put(pcall(vim.deepcopy, { a = coroutine.create(function() end) }))
  put(pcall(vim.tbl_extend, 'x', {}, {}))
  put(pcall(vim.fs.joinpath, 1, {}))
  put(pcall(vim.fs.dirname, 1))
  put(pcall(vim.split, 'a', 1))
  put(pcall(vim.fs.dir, 1))
  put(pcall(vim.lsp.start, {}))
  put(pcall(vim.lsp.start, { cmd = 'x', name = 'y' }))
  put(pcall(vim.lsp.rpc.start, 'x'))
  put(pcall(vim.lsp.rpc.start, { '/nonexistent/x' }))
  put(pcall(vim.lsp.rpc.connect, 1))
  put(pcall(vim.lsp.rpc.start, { 'x' }, { notification = 1 }))
  put(pcall(vim.lsp.semantic_tokens.enable, 1))
  put(pcall(vim.lsp.semantic_tokens.start, 0, 1))
  put(pcall(vim.lsp.semantic_tokens.highlight_token, {}, 0, 0, 'X', { priority = 'x' }))
  put(pcall(vim.lsp.completion.enable, 1, 2, 3))
  put(pcall(vim.lsp.completion._lsp_to_complete_items, { {} }, 'a'))
  put(pcall(vim.lsp.completion._lsp_to_complete_items, { vim.NIL }, 'a'))
end
function C.traceback()
  put((xpcall(vim.lsp.semantic_tokens.start, function(e)
    return (debug.traceback(e))
  end, 0, 1)))
  local _, e = xpcall(vim.deepcopy, debug.traceback, { { io.stdout } })
  put(e)
end
function C.dirname()
  local parts = { '', '/', 'a', '.', '..', 'a b', '\n', '\0', 'é', '\255' }
  local bad = {}
  for _, a in ipairs(parts) do
    for _, b in ipairs(parts) do
      for _, c in ipairs(parts) do
        for _, d in ipairs(parts) do
          local s = a .. b .. c .. d
          bad[#bad + 1] = vim.inspect(vim.fs.dirname(s))
        end
      end
    end
  end
  put(table.concat(bad, '|'))
  put(vim.fs.dirname(nil))
end
function C.deepcopy()
  local mt = {
    __index = function(_, k)
      return k
    end,
    __newindex = function()
      error('no')
    end,
  }
  local t = setmetatable({ 1, 2, { 3 } }, mt)
  local a = vim.deepcopy(t)
  put(getmetatable(a) == mt, rawget(a, 3), a.x)
  local s = {}
  put(vim.deepcopy({ s, s })[1] == vim.deepcopy({ s, s })[2])
  local c = vim.deepcopy({ s, s })
  put(c[1] == c[2])
  local n = vim.deepcopy({ s, s }, true)
  put(n[1] == n[2])
  local k = { [{ 1 }] = 2, [vim.NIL] = 3, f = print, [print] = vim.NIL, [1.5] = 0 / 0 }
  local d = vim.deepcopy(k)
  put(d[vim.NIL], d.f == print, d[print] == vim.NIL, d[1.5] ~= d[1.5])
  put(pcall(vim.deepcopy, setmetatable({}, { __metatable = false })))
  put(pcall(vim.deepcopy, setmetatable({}, { __metatable = 'x' })))
  put(pcall(vim.deepcopy, setmetatable({}, { __metatable = { __index = { z = 1 } } })))
  put(getmetatable(vim.deepcopy(vim.empty_dict())) == getmetatable(vim.empty_dict()))
  local r = {}
  r.r = r
  local rr = vim.deepcopy(r)
  put(rr.r == rr, rr ~= r)
  local deep = {}
  for _ = 1, 3000 do
    deep = { deep }
  end
  put((pcall(vim.deepcopy, deep, true)))
end
