-- Normal-mode commands from normal.c: motions, Visual/Select mode, redo, counts, errors.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  if vim.env.REOVIM_TRACE then vim.fn.writefile({label}, vim.env.REOVIM_TRACE, 'a') end
  local ok, value = pcall(fn)
  -- Lua tracebacks from default mappings carry load addresses; undo messages carry elapsed time
  report[#report + 1] = {label, hex((vim.inspect({ok, value}):gsub('0x%x+', '0x?'):gsub('%d+ seconds? ago', 'N seconds ago'):gsub('%d%d:%d%d:%d%d', 'HH:MM:SS')))}
end
local function t(s) return vim.api.nvim_replace_termcodes(s, true, true, true) end
local base = {
  'alpha beta gamma delta', '\tindented with tab', '    four spaces here', '', 'int main(void) { return foo(bar[1], "s"); }',
  'x = 0x0f + 007 - 12', 'short', 'a much longer line with many words in it, really', '  /* comment one */', '#if defined(X)', '#else',
  '#endif', 'tab\there\tand\tthere', 'wide 한글 문자 mixed ｆｕｌｌ', 'ÄÖÜ äöü ß éè', 'word.with-punct_and:colons', 'last line.',
}
local optsets = {
  {}, {selection = 'exclusive'}, {selectmode = 'mouse,key,cmd'}, {virtualedit = 'all'}, {virtualedit = 'onemore'}, {startofline = false}, {wrap = false, sidescroll = 1},
  {whichwrap = 'b,s,h,l,<,>,~,[,]'}, {cpoptions = 'aABceFs_qr$'}, {tildeop = true}, {scrolloff = 3}, {keymodel = 'startsel,stopsel'}, {iskeyword = '@,48-57,_,-,.'},
}
local keys = {
  'l', 'h', 'j', 'k', '3l', '5j', '$', '0', '^', '_', '3_', 'g_', 'G', 'gg', '5G', '5gg', '50%', '3|', 'w', 'W', 'b', 'B', 'e', 'E', 'ge', 'gE', '3w', '2b', '5e', '$w', 'Gw', 'ggb', '$l', '0h', 'Gj', 'ggk',
  '<Space>', '<BS>', '<C-h>', '$<Space>', '2G0<BS>', '<Right>', '<Left>', '<Up>', '<Down>', '<S-Right>', '<S-Left>', '<C-Right>', '<C-Left>', '<Home>', '<End>', '<C-Home>', '<C-End>', '3<End>', '<kHome>', '<kEnd>',
  'fa', 'Fa', 'ta', 'Ta', 'fa;', 'fa,', '2fa', '$Fa;', 'fz', '3;', 'f<C-v>a', 't<Tab>', 'f한', '}', '{', '2}', 'G{', ')', '(', '3)', 'G(', ']]', '[[', '][', '[]', '5G%', '5Gf(%', '5Gf[%', '9Gf/%', '10G%', '10G%%', '[(', '[{', '])', ']}', '5G$[{', '5Gfb[(',
  'gj', 'gk', 'g0', 'g^', 'g$', 'gm', 'gM', '50gM', 'go', '10go', 'g<Home>', 'g<End>', 'g<Down>', 'g<Up>', 'H', 'M', 'L', '3H', '2L', 'zt', 'zz', 'zb', 'z<CR>', 'z.', 'z-', '<C-e>', '<C-y>', '<C-d>', '<C-u>', '<C-f>', '<C-b>', 'zh', 'zl', 'zs', 'ze', 'zH', 'zL',
  'v', 'V', '<C-v>', 'vl', 'vlo', 'vjO', '<C-v>jlO', '<C-v>jlo', 'vv', 'vV', 'v<C-v>', 'Vv', 'V<C-v>', '<C-v>v', 'v<Esc>', 'vj<Esc>gv', 'vj<Esc>gvo', 'Vj<Esc>jgv', 'vj<Esc>Vgv', 'gv', 'viw', 'vaw', 'vip', 'vi(', '5Gfbvi(', '5Gfbva[', 'v$', 'v$h', 'vG', 'vgg', 'v3l', '1v', 'vl<Esc>1v', 'Vj<Esc>j1v', '<C-v>jl<Esc>j1v', 'vl<Esc>3v',
  'gh', 'gH', 'g<C-h>', 'ghl', 'gh<C-g>', 'v<C-g>', 'V<C-g><C-g>', 'gh<C-o>l', 'ghX', 'gHY', '<S-Right>', '<S-Down>', '<S-End>', 'v<S-Right>', 'gh<Right>', 'gh<S-Right>', 'vl<C-g><C-o>w',
  'x', 'X', '3x', 'dw', 'dd.', 'x.', '3x.', 'dw..', 'cwX<Esc>.', 'cwX<Esc>w.', 'A!<Esc>j.', 'ix<Esc>3.', '3ix<Esc>.', 'oabc<Esc>.', 'Oabc<Esc>j.', 'rx.', '3rxj.', '~.', 'J.', '>>.', '"add"aP.', 'yyp.', 'p', 'P', '3p', 'yyP', 'yw$p', 'ywgP', 'ywgp', 'yy]p', 'yy[p', 'dd"1p.', '"1pu.u.',
  'rx', 'r<CR>', '3rx', '$3rx', 'r<Esc>', 'Rxy<Esc>', 'R<BS><Esc>', 'gRxy<Esc>', 'grx', '3grx', 'g?w', 'g??', 'gUw', 'guu', 'g~~', '~', '3~', '$~', 'ia<Esc>', 'Ia<Esc>', 'aa<Esc>', 'Aa<Esc>', 'gIa<Esc>', '3ia<Esc>', 'ia<Esc>jgi!<Esc>', 'oa<Esc>', 'Oa<Esc>', '3ox<Esc>', 's!<Esc>', 'S!<Esc>', '3s!<Esc>', 'C!<Esc>', 'D', '3D', 'Y', 'yyjp', 'J', 'gJ', '3J', 'xp', 'ddp', 'u', 'xu', 'xu<C-r>', 'xxU', 'xxUU', 'x<C-r>',
  'ma`a', 'majj`a', "majj'a", 'majd`a', "majy'a", 'mAj`A', "m'jj''", 'm`jj``', 'jj`[', "jj']", 'vj<Esc>`<', "vj<Esc>'>", '`"', '`^', '`.', 'ix<Esc>j`.', 'ix<Esc>jg;', 'ix<Esc>jg;g,', 'm<', 'm>', 'm[jm]', 'mzdmz', '`z', "'z", 'jj<C-o>', 'Gj<C-o><C-i>', 'gg5G<C-o><C-o><Tab>',
  '*', '#', 'g*', 'g#', '3*', 'w*', '5Gw*', '16G*', '16Gg*', '4G*', '/gam<CR>', '?alp<CR>', '/gam<CR>n', '/a<CR>nN', '/a<CR>3n', '/nope<CR>', 'n', 'N', '/a/e<CR>', '/^#<CR>n', 'gd', '5Gwgd', '5GwgD', '5Gfbgd', '1gd', '5G3wgd', '[i', ']i', '[d', ']d', '[I', ']I', '[<C-i>', ']<C-d>',
  '<C-a>', '<C-x>', '5<C-a>', '6Gw<C-a>', 'v<C-a>', 'Vjg<C-a>', '&', 'g&', ':s/a/A/<CR>j&', ':s/a/A/<CR>jg&', 'q', 'qaxq@a', 'qaxq@@', 'qaxq3@a', 'qaxqu@a', '@:', ':s/a/b/<CR>j@:', ':s/a/b/<CR>j@:@@', '@a', '"ayy"Ayy"ap', '"_dd', '"=1+1<CR>p', '"zp', '"', '"<Esc>', '"@', '".p', 'ix<Esc>".p', '":p', '"%p', '"#p', '"/p',
  '<C-g>', 'g<C-g>', '2<C-g>', 'ga', '14Gwga', 'g8', '14Gwg8', '8g8', '<C-l>', '<Esc>', '3<Esc>', 'd<Esc>', '"a<Esc>', 'd<C-c>', '<C-\\><C-n>', '<C-\\>x', 'g<Esc>', 'z<Esc>', 'ZX', 'zx', 'zX', 'zn', 'zN', 'zi', 'zfjzo', 'zfjzc', 'zfjza', 'zfjzA', 'zfjzv', 'zfjzM', 'zfjzR', 'zfjzmzr', 'zfjzjzk', 'zfj[z', 'zfj]z', 'zfjzE', 'zF', '3zF', 'zfjzcjzj', 'z=', 'zg', 'zw', 'zug', 'z5<CR>', 'z+', 'z^',
  '<C-w>s', '<C-w>v', '<C-w>n', '<C-w>sj<C-w>k', '<C-w>s<C-w>c', '<C-w>s<C-w>o', '<C-w>', '<C-w><Esc>', '3<C-w>_', '<C-w>3_', '<C-^>', '3<C-^>', 'gt', 'gT', 'g<Tab>', '<C-]>', 'g]', 'g<C-]>', '<C-t>', 'gf', 'gF', '<C-w>f',
  '3', '0', '10', '3d2w', '2d3d', '2"a3dd"ap', 'd2', '2d', 'dg', 'dz', 'dq', 'd"', 'y"ayy', '"a"byy"bp', 'dd3.', '3dd.', '2.', '<Del>', '3<Del>', '12<Del>x', '1<BS>2x', '5<kDel>x', 'da', 'di', 'ya<Esc>', 'vi<Esc>', 'va<', 'diw', 'daw', '3daw', 'di"', '5Gf"di"', 'ci(X<Esc>', '5Gfbci(X<Esc>', 'dit', 'yis', 'dap', 'gqq', 'gqap', 'gww', 'gwap', '==', '=j', '!!', 'gUiw', 'g@@', 'gJ', 'gp', 'gP', 'gi', 'gI', 'ga', 'g8', 'gn', 'gN', 'dgn', 'g+', 'g-', 'xg-g+', 'g,', 'g;', 'g&', 'gt', 'gT', 'g<', 'g?g?', 'gq', 'gw', 'g<C-a>', 'gz', 'g]',
}
local order = {'selection', 'selectmode', 'virtualedit', 'startofline', 'wrap', 'sidescroll', 'whichwrap', 'cpoptions', 'tildeop', 'scrolloff', 'keymodel', 'iskeyword'}
local function fresh(o)
  vim.cmd('silent! tabonly!'); vim.cmd('silent! only!'); vim.cmd('silent! %bwipeout!'); vim.cmd('enew')
  vim.cmd('set selection& selectmode& virtualedit& startofline& wrap& sidescroll& whichwrap& cpoptions& tildeop& scrolloff& keymodel& iskeyword& nohlsearch report& operatorfunc=')
  for k, v in pairs(o) do vim.o[k] = v end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, base)
  vim.cmd('silent! normal! zE')
  for _, r in ipairs({'"', 'a', 'b', 'z', '/'}) do vim.fn.setreg(r, '') end
  vim.cmd('delmarks! | delmarks A-Z0-9 | clearjumps'); vim.v.errmsg = ''
  vim.cmd('normal! ' .. t('<Esc>') .. 'gg0')
end
local function state()
  local w = vim.fn.winsaveview()
  return {vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getcurpos(), vim.fn.mode(1), vim.fn.getpos('v'), vim.fn.visualmode(), vim.fn.getreg('"'), vim.fn.getregtype('"'), vim.fn.getreg('a'),
          vim.fn.getpos("'["), vim.fn.getpos("']"), vim.fn.getpos("'<"), vim.fn.getpos("'>"), vim.fn.getpos("''"), vim.v.errmsg, w.topline, w.leftcol, w.skipcol, vim.fn.winnr('$'), vim.fn.tabpagenr('$'),
          vim.fn.bufname('%'), vim.fn.foldclosed('.'), vim.fn.getreg('/'), vim.v.count, vim.fn.getreg('.'), vim.fn.reg_recording()}
end
for oi, o in ipairs(optsets) do
  local name = {}
  for _, k in ipairs(order) do if o[k] ~= nil then name[#name + 1] = k .. '=' .. tostring(o[k]) end end
  for ki, k in ipairs(keys) do
    -- every key under the default options, a rotating quarter of them elsewhere
    if oi == 1 or (ki + oi) % 4 == 0 then
      record(('[%s] %s'):format(table.concat(name, ','), k), function()
        fresh(o)
        vim.cmd('messages clear')
        local ok, err = pcall(vim.api.nvim_feedkeys, t(k), 'tx', false)
        local s = state()
        s[#s + 1] = ok or tostring(err)
        s[#s + 1] = vim.fn.execute('messages'):sub(1, 300)
        return s
      end)
    end
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
