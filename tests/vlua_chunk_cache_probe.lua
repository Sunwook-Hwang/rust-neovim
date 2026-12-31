-- Observable behaviour of luaeval() and v:lua calls that the compiled-chunk cache must keep.
-- Each record is "name<TAB>value". Records named "identity:*" differ by design between the
-- C editor (fresh function per call) and rvi (cached function); the driver checks them apart.
local out = {}
local function rec(name, value)
  out[#out + 1] = name .. '\t' .. tostring(value):gsub('\n', '\\n')
end
local function try(expr)
  local ok, res = pcall(vim.api.nvim_eval, expr)
  if ok then
    return 'ok:' .. vim.inspect(res)
  end
  return 'err:' .. tostring(res)
end

-- 1. Repeated calls (cache hits) return correct values and see the current arguments.
for i = 1, 3 do
  rec('luaeval_arg_' .. i, try(('luaeval("_A * 2", %d)'):format(i)))
  rec('luaeval_nil_' .. i, try('luaeval("select(\'#\', ...)")'))
end
_G.t2_add = function(a, b)
  return a + b
end
for i = 1, 3 do
  rec('vlua_' .. i, try(('v:lua.t2_add(%d, 10)'):format(i)))
end
rec('vlua_argcount', try('v:lua.t2_add(1)'))

-- 2. Globals and modules are resolved at run time, not at compile time.
_G.t2_add = function(a, b)
  return a * b
end
rec('vlua_redefined', try('v:lua.t2_add(3, 10)'))
package.loaded['t2_mod'] = {
  get = function()
    return 'first'
  end,
}
rec('vlua_require_1', try("v:lua.require't2_mod'.get()"))
package.loaded['t2_mod'] = {
  get = function()
    return 'second'
  end,
}
rec('vlua_require_2', try("v:lua.require't2_mod'.get()"))
_G.t2_value = 1
rec('luaeval_global_1', try('luaeval("t2_value")'))
_G.t2_value = 2
rec('luaeval_global_2', try('luaeval("t2_value")'))

-- 3. Compile errors are reported on every call (never cached).
for i = 1, 2 do
  rec('luaeval_syntax_' .. i, try('luaeval("1 +")'))
  rec('vlua_syntax_' .. i, try('v:lua.t2_add.(1)'))
end

-- 4. Runtime errors keep the chunk names in messages and tracebacks.
for i = 1, 2 do
  rec('luaeval_runtime_' .. i, try('luaeval("error(\'boom\')")'))
  rec('vlua_missing_' .. i, try('v:lua.t2_missing(1)'))
end
rec('luaeval_source', try('luaeval("debug.getinfo(1, \'S\').source")'))
_G.t2_caller_source = function()
  return debug.getinfo(2, 'S').source
end
rec('vlua_source', try('v:lua.t2_caller_source()'))

-- 5. setfenv on the chunk must not leak into the next call.
for i = 1, 2 do
  rec('luaeval_setfenv_' .. i, try('luaeval("setfenv(1, {x = 5}) and x")'))
end
rec('luaeval_after_setfenv', try('luaeval("type(setfenv)")'))

-- 6. The sandbox check still runs before any lookup.
rec('luaeval_sandbox_warm', try('luaeval("40 + 2")'))
-- Only the E48 part: the prefix names a built-in runtime chunk, which rvi currently reports as
-- [string "?"] (pre-existing, unrelated to this cache).
rec('luaeval_sandbox', tostring(select(2, pcall(vim.cmd, 'sandbox call luaeval("40 + 2")'))):match('E48:.*'))

-- 7. More distinct chunks than the cache bound, then the early ones again.
local sum = 0
for round = 1, 2 do
  for i = 1, 300 do
    sum = sum + vim.api.nvim_eval(('luaeval("%d + 0")'):format(i))
  end
end
rec('luaeval_overflow_sum', sum)
rec('luaeval_long', try('luaeval("' .. string.rep('1 + ', 400) .. '1")'))

-- 8. Statusline items go through the same path on every redraw.
_G.t2_stl_get = function()
  return _G.t2_stl
end
for i = 1, 3 do
  _G.t2_stl = 'stl' .. i
  local res = vim.api.nvim_eval_statusline('%{%v:lua.t2_stl_get()%}|%{luaeval("t2_stl")}', {})
  rec('stl_' .. i, res.str)
end

-- 9. Function identity of the chunk across calls (differs by design).
local seen, distinct = {}, 0
_G.t2_caller = function()
  local f = debug.getinfo(2, 'f').func
  if not seen[f] then
    seen[f] = true
    distinct = distinct + 1
  end
  return 0
end
-- luaeval() wraps the expression in parentheses, so the chunk frame is not a tail call.
for _ = 1, 3 do
  vim.api.nvim_eval('luaeval("t2_caller()")')
end
rec('identity:vlua_distinct_chunk_functions', distinct)

vim.fn.writefile(out, vim.env.T2_REPORT)
