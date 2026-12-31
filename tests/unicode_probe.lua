-- Exercise the actual window width/class pipeline, including custom emoji widths.
local texts = {'', 'ASCII', '\tA\t', '한글🙂é', '한', '́̈̂', '👨‍👩‍👧‍👦', '🇰🇷🇺🇸',
  '❤️', '👍🏽', '©️', 'لا', 'لأ', '日本語', 'αβ', '²₃', '⠀', ' ', '‍',
  string.char(0xff), string.char(0xc0, 0x80), string.char(0xe2, 0x82)}
local report = {}
vim.bo.tabstop = 8
vim.bo.vartabstop = '2,4,8'
for _, emoji in ipairs({false, true}) do
  vim.o.emoji = emoji
  for _, ambi in ipairs({'single', 'double'}) do
    vim.o.ambiwidth = ambi
    for _, custom in ipairs({{}, {{0x1f300, 0x1faff, 1}, {0x20000, 0x2ffff, 2}}}) do
      vim.fn.setcellwidths(custom)
      for _, printable in ipairs({'@,161-255', '@,161-255,^173'}) do
        vim.o.isprint = printable
        for _, keywords in ipairs({'@,48-57,_,128-255', '@,48-57,_'}) do
          vim.bo.iskeyword = keywords
          for _, text in ipairs(texts) do
            vim.api.nvim_buf_set_lines(0, 0, -1, false, {text})
            for _, col in ipairs({0, 1, 7, 79}) do
              report[#report + 1] = {vim.fn.strwidth(text), vim.fn.strdisplaywidth(text, col),
                vim.fn.charclass(text), vim.fn.virtcol({1, math.max(1, #text)})}
            end
          end
        end
      end
    end
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
