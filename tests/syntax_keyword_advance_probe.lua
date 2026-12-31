local report = {}
for _, engine in ipairs({1, 2}) do
  for _, text in ipairs({'alpha beta', 'é alpha', '한글 alpha', 'alpha🙂 beta', string.rep('a', 80), string.rep('a', 81), 'alpha'..string.char(0xff)..' beta'}) do
    vim.o.regexpengine = engine
    vim.cmd('enew!')
    vim.bo.iskeyword = '@,48-57,_,128-255'
    vim.api.nvim_buf_set_lines(0,0,-1,false,{text, text, text})
    vim.cmd('syntax clear')
    vim.cmd('syntax keyword RWord alpha beta é 한글 '..string.rep('a',80)..' '..string.rep('a',81))
    for _, ignore in ipairs({false, true}) do
      vim.cmd(ignore and 'syntax case ignore' or 'syntax case match')
      local values = {}
      for _, row in ipairs({3,1,2}) do
        for col=1,#text+1 do
          values[#values+1] = vim.fn.synIDattr(vim.fn.synID(row,col,1),'name')
        end
      end
      vim.fn.setline(2, 'é alpha🙂 한글')
      for col=1,#vim.fn.getline(2)+1 do values[#values+1] = vim.fn.synIDattr(vim.fn.synID(2,col,1),'name') end
      report[#report+1] = {tostring(engine)..':'..text:gsub('.',function(c) return ('%02x'):format(c:byte()) end)..':'..tostring(ignore),true,vim.inspect(values):gsub('.',function(c) return ('%02x'):format(c:byte()) end)}
    end
  end
end
vim.cmd('enew!')
vim.cmd('syntax clear')
vim.cmd('syntax case ignore')
vim.cmd('syntax keyword Folded alpha gamma')
vim.cmd('syntax case match')
vim.cmd('syntax keyword Exact alpha')
vim.cmd('syntax keyword Inner gamma contained')
vim.api.nvim_buf_set_lines(0, 0, -1, false, {'alpha,ALPHA alphax gamma', 'alpha'})
local matches = {}
for _, pos in ipairs({{1, 1}, {1, 7}, {1, 13}, {1, 20}, {2, 1}}) do
  matches[#matches + 1] = vim.fn.synIDattr(vim.fn.synID(pos[1], pos[2], 1), 'name')
end
assert(vim.deep_equal(matches, {'Exact', 'Folded', '', 'Folded', 'Exact'}), vim.inspect(matches))
report[#report + 1] = {'mixed keyword tables', true, vim.inspect(matches):gsub('.', function(c)
  return ('%02x'):format(c:byte())
end)}
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
