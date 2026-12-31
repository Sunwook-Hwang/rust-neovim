-- Direct regex grapheme execution must retain option changes and byte semantics.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local texts = {'', 'ASCII', '한글🙂é', '한', 'á̈̂b', '👨‍👩‍👧‍👦x', '🇰🇷🇺🇸',
  '👍🏽❤️', 'لا لآ لأ لإ', '\192\128a', '\252\128\128\128\128\128a', '\255\128a',
  'a\204', 'a\240\159', 'a\237\160\128b', 'a\r\nb'}
local patterns = {'.', '..', '.*', [[\Z.]], [[\Z.*]], [[\%C]], 'a', 'á', 'ل', 'لا',
  [[\(.*\)\1]], [[\(.\)\@=\1]], [[.\@<=.]], [[\%(.\|a\)*]], [[[^a]*]], '^.*$'}
for _, shape in ipairs({false, true}) do
  for _, bidi in ipairs({false, true}) do
    vim.o.arabicshape, vim.o.termbidi = shape, bidi
    for engine = 0, 2 do
      vim.o.regexpengine = engine
      for ti, text in ipairs(texts) do
        for pi, pattern in ipairs(patterns) do
          local label = tostring(shape)..':'..tostring(bidi)..':'..engine..':'..ti..':'..pi
          record(label, function()
            return {vim.fn.matchstrpos(text, pattern), vim.fn.substitute(text, pattern, '<&>', 'g'),
                    vim.fn.split(text, pattern, true)}
          end)
        end
      end
      vim.api.nvim_buf_set_lines(0, 0, -1, false, {'á🙂لا', '한👨‍👩‍👧‍👦', 'ASCII á'})
      for pi, pattern in ipairs(patterns) do
        for _, flags in ipairs({'W', 'bW', 'eW', 'beW'}) do
          record(tostring(shape)..':'..tostring(bidi)..':'..engine..':'..pi..':'..flags, function()
            vim.api.nvim_win_set_cursor(0, {2, 0})
            return vim.fn.searchpos(pattern, flags)
          end)
        end
      end
    end
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
