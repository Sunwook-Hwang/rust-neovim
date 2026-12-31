-- sort() and uniq() with the ignore-case flag: the C editor compares with
-- STRICMP (the C library's byte-wise strcasecmp), not with the UTF-8 aware
-- case folding used by ==? and friends.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local lists = {
  ascii = {'b', 'A', 'a', 'B', 'c', 'C', 'ab', 'AB', 'Ab'},
  accented = {'é', 'É', 'e', 'E', 'ÿ', 'Ÿ', 'ß', 'ẞ'},
  ['accented-reversed'] = {'ẞ', 'ß', 'Ÿ', 'ÿ', 'E', 'e', 'É', 'é'},
  ['single-bytes'] = {'\233', '\201', '\255', '\128', 'e', 'E', '\201', '\233'},
  greek = {'ω', 'Ω', 'α', 'Α', 'σ', 'ς', 'Σ'},
  cyrillic = {'я', 'Я', 'а', 'А', 'ё', 'Ё'},
  wide = {'ａ', 'Ａ', '한', '한', 'ǆ', 'ǅ', 'Ǆ'},
  ['mixed-words'] = {'Zoë', 'zoË', 'ZOE', 'zoe', 'Ärger', 'ärger', 'Arger', 'ÄRGER'},
  ['mixed-types'] = {'É', 1, 'é', {'É'}, {'é'}, 1.5, 'e'},
}
local names = vim.tbl_keys(lists); table.sort(names)
for _, name in ipairs(names) do
  for _, flag in ipairs({"'i'", '1', "''", "'l'"}) do
    for _, call in ipairs({'sort', 'uniq'}) do
      record(call .. ' ' .. name .. ' ' .. flag, function()
        vim.g.probe_list = lists[name]
        return vim.api.nvim_eval(call .. '(copy(g:probe_list), ' .. flag .. ')')
      end)
    end
    record('sort-uniq ' .. name .. ' ' .. flag, function()
      vim.g.probe_list = lists[name]
      return vim.api.nvim_eval('uniq(sort(copy(g:probe_list), ' .. flag .. '), ' .. flag .. ')')
    end)
  end
end
-- The comparison operators and index() keep the UTF-8 aware folding.
for _, expression in ipairs({
  [['é' ==? 'É']], [["\xe9" ==? "\xc9"]], [[index(['é'], 'É', 0, 1)]], [[count(['é', 'É'], 'É', 1)]],
  [[['é'] ==? ['É'] ]], [['é' <? 'Z']], [['É' >? 'é']],
}) do
  record(expression, function() return vim.api.nvim_eval(expression) end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
