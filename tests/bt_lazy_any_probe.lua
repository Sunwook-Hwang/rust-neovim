-- Backtracking '.' repeats scan only one byte past the remaining count (perf round 13).
-- Compare lazy, bounded and greedy '.' repeats in the backtracking engine over ASCII runs
-- whose count bound lands before combining characters, multibyte and invalid bytes, NUL
-- line ends, long lines and multi-line '\_.' repeats, through string and buffer matching.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local comb = 'e\204\129'
local texts = {
  '',
  'a',
  'az',
  'abcdefghz',
  'abcdefgh' .. comb .. 'z',
  'ab' .. comb .. 'cdefghijklmnz',
  'abcd' .. comb .. comb .. 'xyz',
  'a' .. comb .. 'z',
  'aé日本zz',
  'ab\255\254cdz',
  'a\195',
  string.rep('a', 7) .. comb .. string.rep('b', 9) .. 'z',
  string.rep('abcdefgh', 40) .. comb .. 'z' .. string.rep('q', 30),
  string.rep('x', 3000) .. 'a' .. string.rep('y', 2000) .. 'z' .. string.rep('w', 500),
  'a' .. string.rep('é', 20) .. 'z',
  'a\tb c\td z',
}
for n = 1, 17 do texts[#texts + 1] = 'a' .. string.rep('c', n) .. comb .. string.rep('d', 17 - n) .. 'z' end
local pats = {
  [[a.\{-}z]], [[a.\{-}e]], [[a.\{-3}]], [[a.\{-2,5}]], [[a.\{-1,}z]], [[a.\{-,4}z]],
  [[a.\{3}]], [[a.\{2,6}]], [[a.\{8}]], [[a.\{9}]], [[a.\{10}]], [[a.*z]], [[a.\+]],
  [[^.\{-}\ze\%u0301]], [[.\{-}$]], [[a.\{-}\%(z\|\%u0301\)]], [[\c[A].\{-}Z]],
  [[a.\{-}d\{3}]], [[b.\{-}b]], [[a.\{1,1}]],
}
for _, re in ipairs({1, 0, 2}) do
  for pi, p in ipairs(pats) do
    local pat = '\\%#=' .. re .. p
    record(('matchstrpos re=%d p%d'):format(re, pi), function()
      local out = {}
      for _, t in ipairs(texts) do out[#out + 1] = vim.fn.matchstrpos(t, pat) end
      return out
    end)
    record(('substitute re=%d p%d'):format(re, pi), function()
      local out = {}
      for _, t in ipairs(texts) do out[#out + 1] = vim.fn.substitute(t, pat, '<&>', 'g') end
      return out
    end)
  end
end
local function buffer_case(label, re, cmd)
  record(label .. ' re=' .. re, function()
    vim.o.regexpengine = re
    vim.cmd('enew!')
    vim.api.nvim_buf_set_lines(0, 0, -1, false, texts)
    vim.cmd(cmd)
    return vim.api.nvim_buf_get_lines(0, 0, -1, false)
  end)
end
for _, re in ipairs({1, 0}) do
  buffer_case('sub lazy', re, [[silent! %s/a.\{-}z/[&]/g]])
  buffer_case('sub lazy bound', re, [[silent! %s/a.\{-4,9}d/[&]/g]])
  buffer_case('sub multiline lazy', re, [[silent! %s/a\_.\{-}z/[&]/g]])
  buffer_case('sub multiline count', re, [[silent! %s/z\_.\{3}/[&]/g]])
  buffer_case('sub multiline greedy', re, [[silent! %s/w\_.\{-1,40}a/[&]/]])
  record('search positions re=' .. re, function()
    vim.o.regexpengine = re
    vim.cmd('enew!')
    vim.api.nvim_buf_set_lines(0, 0, -1, false, texts)
    local out = {}
    for _, p in ipairs({[[a.\{-}z]], [[a.\{-2,5}c]], [[a\_.\{-}b]], [[e.\{-}z]]}) do
      vim.fn.cursor(1, 1)
      for _ = 1, 30 do
        local pos = vim.fn.searchpos(p, 'W')
        out[#out + 1] = pos
        if pos[1] == 0 then break end
      end
    end
    return out
  end)
end
vim.o.regexpengine = 0
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
