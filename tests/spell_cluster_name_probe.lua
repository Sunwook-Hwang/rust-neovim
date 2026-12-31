-- The @Spell and @NoSpell syntax clusters are recognised by an ASCII-only
-- case-insensitive name comparison in the C editor, so a cluster spelled with
-- U+017F (which case-folds to "s") is an ordinary cluster there.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local names = {
  'Spell', 'spell', 'SPELL', 'ſpell', 'ſPELL', 'Spellſ', 'Spel', 'Spélł',
  'NoSpell', 'nospell', 'NOSPELL', 'Noſpell', 'noſpell', 'NOſPELL', 'NoSpel',
}
local layouts = {
  {'syn cluster N contains=ProbeInner'},
  {'syn cluster N contains=ProbeInner', 'syn match ProbeOuter /wrold.*/ contains=@N'},
  {'syn cluster N contains=ProbeInner', 'syn match ProbeOuter /wrold.*/ contains=@N,ProbeInner'},
  {'syn cluster N add=ProbeInner', 'syn region ProbeOuter start=/wrold/ end=/$/ contains=@N'},
  {'syn cluster Spell contains=ProbeInner', 'syn cluster N contains=ProbeInner', 'syn match ProbeOuter /wrold.*/ contains=@Spell,@N'},
  {'syn cluster NoSpell contains=ProbeInner', 'syn cluster N contains=ProbeInner', 'syn match ProbeOuter /wrold.*/ contains=@N'},
}
vim.cmd('set spell spelllang=en')
for _, name in ipairs(names) do
  for index, layout in ipairs(layouts) do
    record(('%s layout %d'):format(name, index), function()
      vim.cmd('syntax clear')
      vim.api.nvim_buf_set_lines(0, 0, -1, false, {'helo wrold xyzzyq'})
      vim.cmd('syn match ProbeInner /xyzzyq/ contained')
      for _, command in ipairs(layout) do
        vim.cmd((command:gsub('N', function() return name end, 1)))
      end
      local found = {}
      for _, column in ipairs({1, 6, 12}) do
        vim.fn.cursor(1, column)
        found[#found + 1] = vim.fn.spellbadword()
      end
      vim.fn.cursor(1, 1)
      vim.cmd('silent! normal! ]s')
      found[#found + 1] = vim.fn.getpos('.')
      return found
    end)
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
