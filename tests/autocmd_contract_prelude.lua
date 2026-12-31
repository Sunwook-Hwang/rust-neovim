-- Shared helpers of the autocmd contract probes (run unchanged on the C and the Rust editor).
local M = { rows = {} }
local function clean(value)
  if type(value) == 'function' then
    return '<callback>'
  elseif type(value) == 'table' then
    local out = {}
    for key, item in pairs(value) do
      out[key] = clean(item)
    end
    return out
  elseif value == nil then
    return vim.NIL
  end
  return value
end
M.clean = clean
M.group = vim.api.nvim_create_augroup('contract', { clear = true })
function M.reset()
  vim.api.nvim_clear_autocmds({ group = M.group })
  vim.o.eventignore = ''
  vim.o.verbose = 0
  vim.g.trace = {}
  vim.v.errmsg = ''
end
function M.trace(...)
  local t = vim.g.trace
  t[#t + 1] = { ... }
  vim.g.trace = t
end
-- One observation: label, success, returned value, v:errmsg, the trace.
function M.record(label, fn)
  local ok, value = pcall(fn)
  if not ok then
    value = tostring(value):gsub('^.-:%d+: ', '')
  end
  M.rows[#M.rows + 1] = { label, ok, clean(value), vim.v.errmsg, clean(vim.g.trace) }
  vim.v.errmsg = ''
end
-- Output of an Ex command, with the error message when it fails.
function M.ex(command)
  local ok, out = pcall(vim.fn.execute, command)
  return { ok, (tostring(out):gsub('^.-:%d+: ', '')) }
end
function M.finish()
  local file = assert(io.open(os.getenv('REOVIM_REPORT'), 'w'))
  file:write(vim.json.encode(M.rows))
  file:close()
  vim.cmd('qa!')
end
return M
