-- Loading .sug files: valid, missing and damaged in each way the loader reports.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  local text = vim.inspect({ok, value})
  text = text:gsub('[^%s"\']*/tmp[%w_]+/', '<cwd>/')
  report[#report + 1] = {label, hex(text)}
end
vim.o.encoding = 'utf-8'
vim.fn.writefile({'SET UTF-8', 'SAL a A', 'SAL e A', 'SAL b B', 'SAL p B', 'SAL l L', 'SAL m M', 'SAL g K', 'SAL t T', 'SAL h _', ''}, 'sg.aff', 'b')
vim.fn.writefile({'4', 'alpha', 'beta', 'gamma', 'alba', ''}, 'sg.dic', 'b')
vim.fn.mkdir('spell', 'p')
vim.cmd('silent mkspell! spell/ok sg')
local function slurp(name) local f = assert(io.open(name, 'rb')); local d = f:read('*a'); f:close(); return d end
local function spit(name, data) local f = assert(io.open(name, 'wb')); f:write(data); f:close() end
local spl, sug = slurp('spell/ok.utf-8.spl'), slurp('spell/ok.utf-8.sug')
record('sug_size', function() return {#sug, sug:sub(1, 7):byte(1, 7)} end)
local cases = {
  {'magic', 'XIMsug' .. sug:sub(7)}, {'old', sug:sub(1, 6) .. '\0' .. sug:sub(8)}, {'newer', sug:sub(1, 6) .. '\2' .. sug:sub(8)},
  {'time', sug:sub(1, 7) .. '\1\2\3\4\5\6\7\8' .. sug:sub(16)}, {'cut_header', sug:sub(1, 3)}, {'cut_time', sug:sub(1, 10)},
  {'cut_tree', sug:sub(1, 22)}, {'cut_count', sug:sub(1, #sug - 12)}, {'cut_table', sug:sub(1, #sug - 3)}, {'cut_last', sug:sub(1, #sug - 1)},
  {'empty', ''}, {'missing', nil}, {'extra', sug .. 'trailing'},
}
vim.o.runtimepath = vim.fn.getcwd(); vim.o.spell = true
for _, case in ipairs(cases) do
  local name = case[1]:gsub('_', '')
  spit('spell/' .. name .. '.utf-8.spl', spl)
  if case[2] then spit('spell/' .. name .. '.utf-8.sug', case[2]) end
  record('load_' .. case[1], function()
    vim.o.spelllang = name
    local out = vim.fn.execute('let g:r = [spellsuggest("alpa", 5), spellsuggest("gema", 5), soundfold("alpha")]', 'silent!')
    return {out, vim.g.r, vim.fn.execute('let g:r = spellsuggest("beda", 3)', 'silent!'), vim.g.r, vim.v.errmsg}
  end)
  vim.v.errmsg = ''
end
record('load_ok', function() vim.o.spelllang = 'ok'; return {vim.fn.spellsuggest('alpa', 5), vim.fn.spellsuggest('bata', 5)} end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
