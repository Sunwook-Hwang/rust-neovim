-- Keyword matching borrows the active buffer option on every execution.
local report = {}
local texts = {'', 'ascii_123-!', '한글🙂é', 'éß', '\192\128a', '\255\128a', 'a\240\159'}
local patterns = {[[\k]], [[\K]], [[\k*]], [[\K+]], [[\<\k+\>]], [[\(\k\)\1]], [[\k\@<=.]]}
for _, option in ipairs({'@,48-57,_,192-255', '48-57', '_,45', '@,^a', '1-255'}) do
  vim.bo.iskeyword = option
  for engine = 0, 2 do
    vim.o.regexpengine = engine
    for ti, text in ipairs(texts) do
      for pi, pattern in ipairs(patterns) do
        local ok, result = pcall(function()
          vim.api.nvim_buf_set_lines(0, 0, -1, false, {text, 'ascii_123-! 한글🙂'})
          vim.api.nvim_win_set_cursor(0, {1, 0})
          return {vim.fn.matchstrpos(text, pattern), vim.fn.substitute(text, pattern, '<&>', 'g'),
                  vim.fn.searchpos(pattern, 'W')}
        end)
        report[#report + 1] = {option..':'..engine..':'..ti..':'..pi, ok,
          (vim.inspect(result):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
      end
    end
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
