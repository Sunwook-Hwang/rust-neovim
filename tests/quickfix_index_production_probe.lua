-- getqflist()/getloclist()/setqflist() with every kind of value for the "nr" and "id" keys.
-- Regression: an empty string for "nr" (a NULL string in the typval) crashed the Rust build
-- (upstream Test_getqflist_invalid_nr).
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local values = {"''", "'$'", "'$$'", "'x'", "'0'", "'1'", '0', '1', '2', '3', '99', '-1', '[]', '{}', '1.5', 'v:null', 'v:true', 'function("len")', '0z00', "$XXX_DOES_NOT_EXIST_XXX"}
local setups = {empty = 'call setqflist([], "f") | call setloclist(0, [], "f")',
  one = 'call setqflist([], "f") | cexpr "a:1:x" | call setloclist(0, [], "f") | lexpr "b:2:y"',
  three = 'call setqflist([], "f") | cexpr "a:1:x" | cexpr "a:2:y" | cexpr "a:3:z" | colder | call setloclist(0, [], "f") | lexpr "b:1:x" | lexpr "b:2:y"'}
-- pairs() order differs between processes and buffer numbers depend on it
for _, name in ipairs({'empty', 'one', 'three'}) do
  local setup = setups[name]
  for _, key in ipairs({'nr', 'id'}) do
    for _, v in ipairs(values) do
      for _, call in ipairs({"getqflist({'%s': %s})", "getqflist({'%s': %s, 'all': 0})", "getloclist(0, {'%s': %s, 'size': 0, 'title': 0})",
                             "setqflist([], 'r', {'%s': %s, 'title': 'T'})", "setloclist(0, [], 'a', {'%s': %s, 'lines': ['c:9:w']})", "getqflist({'%s': %s, 'id': 0, 'nr': '$'})"}) do
        local expr = call:format(key, v)
        if vim.env.REOVIM_TRACE then vim.fn.writefile({name .. ' / ' .. expr}, vim.env.REOVIM_TRACE, 'a') end
        vim.cmd(setup)
        local ok, value = pcall(vim.fn.eval, expr)
        if type(value) == 'table' then value.id = nil; value.qfbufnr = nil; value.filewinid = nil; value.winid = nil; value.context = nil end
        local after = {vim.fn.getqflist({nr = '$'}).nr, vim.fn.getqflist({nr = 0}).nr, vim.fn.getqflist({title = 0}).title, #vim.fn.getqflist(), #vim.fn.getloclist(0)}
        report[#report + 1] = {name .. ' / ' .. expr, hex(vim.inspect({ok, value, after}))}
      end
    end
  end
end
-- "$" as the count of :cc/:ll means the last entry, valid or not
-- (regression: the Rust build used the number of valid files; upstream Test_browse).
local mixed = "['Xa:5:L5', 'Xa:6:L6', 'Xb:10:L10', 'Xb:11:L11', 'RegularLine1', 'RegularLine2']"
for _, c in ipairs({'c', 'l'}) do
  local get = c == 'c' and 'getqflist({"idx": 0}).idx' or 'getloclist(0, {"idx": 0}).idx'
  for _, cmd in ipairs({'$%s', '1%s', '5%s', '6%s', '7%s', '99%s', '0%s', '-1%s', '$-1%s', '.%s', '.+1%s', '%%%s', '2,$%s', '$%sfirst', '$%snext', '$%sdo let g:n += 1', '$%sfdo let g:n += 1', '%sdo let g:n += 1',
                         '%sfdo let g:n += 1', '2,$%sdo let g:n += 1', '$%sbelow', '$%sabove'}) do
    local ex = cmd:format(c == 'c' and (cmd:find('%%s$') and 'cc' or 'c') or (cmd:find('%%s$') and 'll' or 'l'))
    vim.cmd('silent! %bwipeout! | call setqflist([], "f") | call setloclist(0, [], "f")')
    vim.cmd(('%sgetexpr %s'):format(c, mixed))
    vim.cmd(('silent! %sfirst | silent! %snext'):format(c, c))
    vim.g.n = 0
    local ok, err = pcall(vim.cmd, 'silent ' .. ex)
    report[#report + 1] = {'mixed / ' .. ex, hex(vim.inspect({ok, ok or tostring(err):gsub('^.-:%d+: ', ''), vim.fn.eval(get), vim.g.n, vim.fn.bufname('%'), vim.fn.line('.')}))}
  end
end
table.sort(report, function(a, b) return a[1] < b[1] end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
