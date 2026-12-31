-- count({string}, {needle}, 1): after a failed comparison the C editor skips
-- a whole character including its composing characters (MB_PTR_ADV), so a
-- needle is never found in the middle of one.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local strings = {
  'e\u{301}\u{301}', 'ae\u{301}bE\u{301}', '\u{301}e\u{301}', 'x\u{301}\u{301}y\u{301}',
  '👨\u{200d}👩\u{200d}👧', '👩 👨\u{200d}👩', '🇰🇷🇷', 'a🇷b', '👍🏽🏽', '☝️\u{fe0f}',
  'ᄀ\u{1161}\u{11a8}', '한글 한', 'नमस्ते', 'กำ ำ', 'a\r\nb\n', '\r\n\n', 'abAB', 'aÉé', '\233\201', '',
  'e\u{301}', 'E\u{301}', 'ééÉ',
}
local needles = {
  '\u{301}', 'e', 'E\u{301}', '\u{301}\u{301}', '👩', '\u{200d}', '\u{200d}👩', '🇷', '🏽', '\u{fe0f}',
  '\u{1161}', '\u{11a8}', '한', 'स', '्', 'ำ', '\n', '\r', 'ab', 'É', '\233', '',
}
for _, string in ipairs(strings) do
  for _, needle in ipairs(needles) do
    for _, ic in ipairs({1, 0}) do
      vim.g.probe_string = string; vim.g.probe_needle = needle
      local label = vim.fn.strtrans(string) .. '|' .. vim.fn.strtrans(needle) .. '|' .. ic
      record(label, function() return vim.api.nvim_eval('count(g:probe_string, g:probe_needle, ' .. ic .. ')') end)
    end
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
