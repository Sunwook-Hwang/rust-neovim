-- Behaviour of the code paths rewritten to satisfy `clippy -D warnings`:
-- regex submatch publication (single- and multi-line, both engines), mark
-- validity checks, and floating-window border highlight reporting.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function fresh(text) vim.cmd('enew!'); vim.api.nvim_buf_set_lines(0, 0, -1, false, text) end
for _, engine in ipairs({'\\%#=1', '\\%#=2'}) do
  -- Single-line: every used capture slot is copied, unused slots stay empty.
  record('nine captures '..engine, function()
    return vim.fn.matchlist('abcdefghij', engine..'\\(a\\)\\(b\\)\\(c\\)\\(d\\)\\(e\\)\\(f\\)\\(g\\)\\(h\\)\\(i\\)')
  end)
  record('optional captures '..engine, function()
    return {vim.fn.matchlist('foo123bar-b', engine..'\\(\\a\\+\\)\\(\\d\\+\\)\\(\\a*\\)-\\(z\\)\\?\\(b\\)'),
            vim.fn.matchlist('abc', engine..'\\(x\\)\\?b\\(c\\)'),
            vim.fn.matchstrpos('xxabcabc', engine..'\\(abc\\)\\+'),
            vim.fn.matchstrpos('abc', engine..'b\\zs'),
            vim.fn.match('abc', engine..'$'),
            vim.fn.substitute('a1b22c333', engine..'\\(\\a\\)\\(\\d\\+\\)', '\\2\\1|\\0', 'g')}
  end)
  -- Multi-line: start/end positions of each capture span several lines.
  record('multi-line captures '..engine, function()
    fresh({'alpha one', 'beta two', 'gamma three', 'alpha', 'beta'})
    vim.cmd('silent %s/'..engine..'\\(\\a\\+\\) \\(\\a\\+\\)\\n\\(\\a\\+\\)/\\3<\\2<\\1/e')
    local out = {vim.api.nvim_buf_get_lines(0, 0, -1, false)}
    fresh({'ab', 'cd', 'ef', 'ab'})
    out[#out + 1] = vim.fn.searchpos(engine..'b\\nc\\(d\\)\\n\\(e\\)', 'n')
    out[#out + 1] = vim.fn.searchpos(engine..'\\zsd\\n', 'n')
    out[#out + 1] = vim.fn.searchpos(engine..'f\\n\\zea', 'ne')
    out[#out + 1] = vim.fn.searchpos(engine..'\\(c\\)\\@<=d\\n\\(x\\)\\?', 'n')
    vim.cmd('silent 1,3s/'..engine..'\\(b\\)\\n\\(c\\)\\(d\\)\\n\\(e\\)\\(z\\)\\?/[\\5|\\4|\\3|\\2|\\1]/')
    out[#out + 1] = vim.api.nvim_buf_get_lines(0, 0, -1, false)
    return out
  end)
end
record('mark validity', function()
  fresh({'one', 'two', 'three', 'four'})
  local out = {}
  vim.api.nvim_win_set_cursor(0, {2, 1}); vim.cmd('normal! ma')
  vim.api.nvim_win_set_cursor(0, {4, 2}); vim.cmd('normal! mb')
  vim.cmd('normal! mB')
  out[#out + 1] = {vim.fn.getpos("'a"), vim.fn.getpos("'b")}
  vim.cmd('3,4d')
  -- 'b now points beyond the last line of the current buffer.
  for _, command in ipairs({"normal! 'b", "normal! `b", "normal! 'a", "normal! 'z", "'b", "'a,'b print", "normal! 'B"}) do
    out[#out + 1] = {pcall(vim.cmd, command)}
    out[#out + 1] = vim.api.nvim_win_get_cursor(0)
  end
  -- A file mark of another buffer is not bounds-checked against this one.
  vim.cmd('new'); vim.api.nvim_buf_set_lines(0, 0, -1, false, {'only'})
  out[#out + 1] = {pcall(vim.cmd, "normal! 'B")}
  out[#out + 1] = {pcall(vim.cmd, "normal! 'a")}
  vim.cmd('bwipe!')
  out[#out + 1] = {pcall(vim.cmd, 'delmarks B')}
  return out
end)
record('border highlights', function()
  local out = {}
  vim.cmd('hi LintBorderA guifg=#ff0000'); vim.cmd('hi LintBorderB guifg=#00ff00')
  for _, border in ipairs({'single', 'double', 'rounded', 'solid', 'shadow', 'none',
      {'a', {'b', 'LintBorderA'}, 'c', {'d', 'LintBorderB'}},
      {{'+', 'LintBorderA'}, '-', {'+', 'LintBorderB'}, '|'},
      {{'1', 'LintBorderA'}, {'2', 'LintBorderB'}, '3', {'4', 'LintBorderA'}, '5', {'6', 'LintBorderB'}, {'7', 'LintBorderA'}, '8'},
      {'', '', '', '>', '', '', '', '<'}}) do
    local window = vim.api.nvim_open_win(vim.api.nvim_create_buf(false, true), false,
      {relative = 'editor', row = 1, col = 1, width = 5, height = 2, border = border})
    out[#out + 1] = vim.api.nvim_win_get_config(window).border
    vim.api.nvim_win_close(window, true)
  end
  return out
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
