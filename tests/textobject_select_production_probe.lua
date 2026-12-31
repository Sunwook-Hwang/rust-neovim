-- Block, tag, paragraph and quote text objects from many start positions, operator and Visual.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, hex(vim.inspect({ok, value}))}
end
local text = {
  'call(foo(a, b), [x, {y: 1}], "str (not) \\"esc\\" end", \'it\'\'s\') <b>bold <i>it</i></b>',
  'if (x) {',
  '    y = [1, 2,',
  '         3];',
  '    z = "multi \\\\" + `tick ${a}` + \'q\';',
  '}',
  '',
  '<div class="a > b" id=\'x\'>',
  '  <p>para <br/> text</p>',
  '  <span></span><a href="#">link</a>',
  '</div>',
  '<DIV>upper</div> <x:y z="1">ns</x:y> <unclosed> < notag',
  '',
  '',
  'para two line one',
  '  para two line two "a" "b" \'c\' `d` "unterminated',
  '    ',
  '\t',
  'para three ( unbalanced ] ) } [ < > "',
  'B(nested (deep (er) x) y) <a<b>c> {{}} [[ ]] ""  \'\' ``',
  '.PP',
  'after macro "q1" x "q2"',
  '"start quoted" mid "end quoted"',
}
local starts = {{1, 1}, {1, 6}, {1, 10}, {1, 18}, {1, 23}, {1, 30}, {1, 37}, {1, 44}, {1, 52}, {1, 57}, {1, 64}, {1, 72}, {1, 78}, {2, 4}, {2, 8}, {3, 5}, {3, 10}, {4, 10},
                {5, 10}, {5, 16}, {5, 24}, {5, 37}, {6, 1}, {7, 1}, {8, 1}, {8, 14}, {8, 24}, {9, 4}, {9, 10}, {9, 13}, {9, 22}, {10, 3}, {10, 9}, {10, 18}, {10, 30},
                {11, 2}, {12, 3}, {12, 12}, {12, 20}, {12, 33}, {12, 45}, {12, 53}, {13, 1}, {14, 1}, {15, 5}, {16, 10}, {16, 22}, {16, 30}, {16, 35}, {16, 40}, {17, 2},
                {18, 1}, {19, 12}, {19, 26}, {19, 38}, {20, 3}, {20, 12}, {20, 17}, {20, 29}, {20, 36}, {20, 41}, {20, 46}, {20, 50}, {20, 54}, {21, 1}, {22, 14}, {22, 19}, {23, 1}, {23, 16}, {23, 20}}
local function sweep(tag, motions, setup)
  for _, m in ipairs(motions) do
    record(tag .. m, function()
      local out = {}
      for _, st in ipairs(starts) do
        vim.cmd('silent! %bwipeout!'); vim.cmd('enew'); vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
        if setup then setup() end
        vim.fn.cursor(st[1], st[2]); vim.fn.setreg('"', '')
        vim.v.errmsg = ''
        pcall(vim.cmd, 'silent! normal! ' .. vim.api.nvim_replace_termcodes(m, true, true, true))
        local p = vim.fn.getcurpos()
        out[#out + 1] = ('%d,%d>%d,%d %s%s[%s]%s<%s>'):format(st[1], st[2], p[2], p[3], vim.fn.mode(), vim.v.errmsg ~= '' and '!' or '',
          vim.fn.getreg('"'), table.concat(vim.fn.getpos("'<"), ',', 2, 3) .. '-' .. table.concat(vim.fn.getpos("'>"), ',', 2, 3) .. vim.fn.visualmode(), vim.fn.line('$'))
        pcall(vim.cmd, 'normal! \27')
      end
      return out
    end)
  end
end
local objs = {'i(', 'a(', 'ib', 'ab', 'i)', 'a)', 'i[', 'a[', 'i]', 'a]', 'i{', 'a{', 'iB', 'aB', 'i}', 'a}', 'i<', 'a<', 'i>', 'a>', 'it', 'at', 'ip', 'ap', 'i"', 'a"', "i'", "a'", 'i`', 'a`'}
local ops, vis = {}, {}
for _, o in ipairs(objs) do
  ops[#ops + 1] = 'y' .. o; ops[#ops + 1] = 'y2' .. o; ops[#ops + 1] = 'd' .. o
  vis[#vis + 1] = 'v' .. o .. 'y'; vis[#vis + 1] = 'v' .. o .. o .. 'y'; vis[#vis + 1] = 'v2' .. o .. 'y'; vis[#vis + 1] = 'vl' .. o .. 'y'; vis[#vis + 1] = 'vh' .. o .. 'y'
  vis[#vis + 1] = 'V' .. o .. 'y'; vis[#vis + 1] = 'v' .. o .. o .. o .. 'y'
end
for _, o in ipairs({'y3i(', 'y3it', 'y3at', 'y3ap', 'y3ip', 'c2a"X<Esc>', 'y3a"', "y2i'", 'vjipy', 'vkapy', 'vjjapapy', 'v3ipy', 'vapipy', 'vllllli"y', 'vhhhhha"y', 'v$i"y', 'v0a"y', 'vato<Esc>', 'vatatatd', 'vjity', 'vkaty'}) do ops[#ops + 1] = o end
sweep('', ops)
sweep('', vis)
sweep('sel=exclusive ', vis, function() vim.o.selection = 'exclusive' end)
vim.o.selection = 'inclusive'
sweep('cpo+=M ', {'yi(', 'ya(', 'yi{', 'vi(y', 'va[y'}, function() vim.o.cpoptions = vim.o.cpoptions .. 'M' end)
vim.cmd('set cpoptions&')
sweep('quoteescape ', {'yi"', 'ya"', "yi'", 'vi"y', 'va"a"y'}, function() vim.bo.quoteescape = '\\!' end)
sweep('noquoteescape ', {'yi"', 'ya"', 'vi"y'}, function() vim.bo.quoteescape = '' end)
sweep('ws+matchpairs ', {'yit', 'yat', 'vity', 'yi<', 'ya>'}, function() vim.o.wrapscan = false; vim.bo.matchpairs = '(:),{:},[:],<:>' end)
vim.o.wrapscan = true
sweep('folded ', {'yip', 'yap', 'vipy', 'vapy', 'y2ap', 'dap'}, function() vim.cmd('2,6fold | 15,16fold'); vim.cmd('normal! zM') end)
sweep('para macros ', {'yip', 'yap', 'vapapy', 'dap'}, function() vim.o.paragraphs = 'PP' end)
vim.cmd('set paragraphs&')
sweep('ve=all ', {'yi(', 'yi"', 'yit', 'yap'}, function() vim.o.virtualedit = 'all' end)
vim.o.virtualedit = ''
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
