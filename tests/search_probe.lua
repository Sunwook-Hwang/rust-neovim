-- Compare search statistics and observable search state across both engines.
vim.o.swapfile = false
local buf = vim.api.nvim_create_buf(true, false)
vim.api.nvim_set_current_buf(buf)
local lines = {
  'alpha ALPHA alpha', '한글🙂 alpha', '', 'aaa aaaaa ababab',
  'start alpha', 'end alpha', 'é café 한글', 'omega',
}
vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
local patterns = {
  'alpha', 'ALPHA', '한글', '🙂', 'missing', '^', '$', '\\<',
  'a*', 'a\\+', '\\(ab\\)\\1', 'alpha\\zs', 'alpha\\ze',
  'start\\_.\\{-}end', '\\n\\zs', '\\%3l', '\\%#',
  '\\cALPHA', '\\CALPHA', '\\valpha|한글', '\\Valpha',
  'a.*a', 'a\\@=', 'alpha\\@<=', '[[:alpha:]]\\+',
}
local report = {}
for engine = 0, 2 do
  vim.o.regexpengine = engine
  for _, case in ipairs({ {false, false}, {true, false}, {true, true} }) do
    vim.o.ignorecase, vim.o.smartcase = case[1], case[2]
    for _, magic in ipairs({true, false}) do
      vim.o.magic = magic
      for _, cpo in ipairs({'', 'c'}) do
        vim.o.cpoptions = cpo
        for _, pattern in ipairs(patterns) do
          for _, position in ipairs({{1, 0}, {2, 6}, {3, 0}, {4, 3}, {6, 4}, {8, 0}}) do
            vim.api.nvim_win_set_cursor(0, position)
            vim.fn.setreg('/', 'saved_pattern')
            for _, maxcount in ipairs({0, 1, 3}) do
              local before = vim.api.nvim_win_get_cursor(0)
              -- Upstream repeats the EOF match for \n\zs without a limit.
              local limit = pattern == '\\n\\zs' and maxcount == 0 and 100 or maxcount
              local result = vim.fn.searchcount({pattern = pattern, maxcount = limit, timeout = 0})
              assert(vim.deep_equal(before, vim.api.nvim_win_get_cursor(0)))
              assert(vim.fn.getreg('/') == 'saved_pattern')
              report[#report + 1] = result
              -- Reuse the search statistics cache.
              report[#report + 1] = vim.fn.searchcount({recompute = 0, timeout = 0})
            end
          end
        end
      end
    end
  end
end
-- Repeated calls after a buffer edit must not retain the old compiled pattern.
vim.o.magic, vim.o.cpoptions = true, ''
for _, pattern in ipairs({'alpha', 'omega', '한글'}) do
  vim.api.nvim_buf_set_lines(buf, 0, 1, false, {pattern .. ' ' .. pattern})
  report[#report + 1] = vim.fn.searchcount({pattern = pattern, maxcount = 0, timeout = 0})
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
