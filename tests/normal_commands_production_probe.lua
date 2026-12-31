-- Small Normal-mode commands from normal.c that the main normal probe does not reach:
-- page/tab keys, shifted cursor keys, <Undo>, Visual operators that switch the Visual
-- mode, counts seen through v:count, "Q", prompt buffers, CTRL-O/CTRL-G in Select mode.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function t(s) return vim.api.nvim_replace_termcodes(s, true, true, true) end
local base = {}
for i = 1, 60 do base[i] = ('line %02d alpha beta 0x0f 7 -3 word'):format(i) end
base[10], base[11], base[20], base[21], base[40] = '', '', '', '\tindented', ''
local function fresh(setup)
  vim.cmd('silent! tabonly! | silent! only! | silent! %bwipeout!')
  vim.cmd('enew | set selection& selectmode& keymodel& virtualedit& foldopen& foldmethod& scroll& nrformats& modifiable buftype=')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, base)
  for _, r in ipairs({'"', 'a', 'b', '-', '1'}) do vim.fn.setreg(r, '') end
  vim.cmd('delmarks! | delmarks A-Z0-9 | clearjumps'); vim.v.errmsg = ''
  vim.g.vc = {}
  vim.cmd('normal! ' .. t('<Esc>') .. 'gg0')
  if setup then vim.cmd(setup) end
end
local function state()
  local w = vim.fn.winsaveview()
  return {vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getcurpos(), vim.fn.mode(1), vim.fn.getpos('v'), vim.fn.visualmode(), vim.fn.getreg('"'), vim.fn.getregtype('"'),
          vim.fn.getreg('a'), vim.fn.getreg('-'), vim.fn.getreg('1'), vim.fn.getpos("'["), vim.fn.getpos("']"), vim.fn.getpos("'<"), vim.fn.getpos("'>"), vim.fn.getpos("''"),
          vim.fn.getpos("'a"), vim.v.errmsg, w.topline, w.leftcol, w.curswant, vim.fn.winnr('$'), vim.fn.tabpagenr(), vim.fn.tabpagenr('$'), vim.fn.bufname('%'),
          vim.fn.foldclosed('.'), vim.g.vc, vim.fn.getreg('.'), vim.fn.reg_recorded(), vim.fn.undotree().seq_cur}
end
vim.cmd([[nnoremap ,c <Cmd>call add(g:vc, [v:count, v:count1, v:prevcount])<CR>]])
vim.cmd([[onoremap ,c <Cmd>call add(g:vc, [v:count, v:count1, v:prevcount])<CR>]])
vim.cmd([[xnoremap ,c <Cmd>call add(g:vc, [v:count, v:count1, v:prevcount])<CR>]])
vim.cmd([[onoremap ,o <Cmd>call add(g:vc, v:operator)<CR>]])
vim.cmd([[nnoremap ,o <Cmd>call add(g:vc, v:operator)<CR>]])
local setups = {
  nomodifiable = 'set nomodifiable',
  ['ww=all'] = 'set whichwrap=b,s,h,l,<,>,~,[,]',
  ['sel=old'] = 'set selection=old',
  hlsearch = 'set hlsearch | let @/ = "alpha"',
  quickfix = 'cgetexpr ["x:3:1:three", "x:7:2:seven"] | copen | call setline(1, []) ',
  plain = false,
  tabs = 'tabnew | tabnew | tabfirst',
  folds = '21,30fold | 41,50fold | normal! zM',
  ['folds,fdo-=block'] = '21,30fold | 41,50fold | normal! zM | set foldopen-=block',
  ['sel=exclusive'] = 'set selection=exclusive',
  ['slm=key,km=startsel'] = 'set selectmode=key keymodel=startsel,stopsel',
  ['ve=all'] = 'set virtualedit=all',
  ['nf=alpha,octal'] = 'set nrformats=alpha,octal,hex',
  prompt = 'set buftype=prompt | call prompt_setprompt(bufnr(), "> ")',
}
local keys = {
  '<PageDown>', '<PageUp>', '2<PageDown>', '<PageDown><PageUp>', '<C-f>', '<C-b>', '3<C-f>', '<C-f><C-b>', 'd<PageDown>', 'd<C-f>', '<kPageDown>', '<kPageUp>',
  '<C-PageDown>', '<C-PageUp>', '2<C-PageDown>', '2<C-PageUp>', '3<C-PageDown>', '9<C-PageDown>', 'd<C-PageUp>',
  '<S-Up>', '<S-Down>', 'G<S-Up>', '3<S-Down>', '5G<Up>', '5G3<Up>', '<Up>', '5G-', '5G2-', '-', 'd-', '5Gd-', '5Gd<Up>', '5Gy2<Up>', '5G<C-p>', '5Gk', '5Gdk',
  '<S-Home>', '<S-End>', '<S-Left>', '$<S-Left>', '<S-Right>', '<C-S-Right>', '<End>', '3<End>', '<C-End>', '2<C-End>', 'd<End>', 'd<C-End>', 'v<End>', 'v<C-End>y',
  'x<Undo>', 'xx<Undo>', 'xxx2<Undo>', '<Undo>', 'd<Undo>', 'xu', 'xxx2u', 'u', 'v<Undo>', 'vlu', 'Vu', 'guu', 'gUUguu', 'gUUgugu', 'gUUvjU<Esc>gvu', 'gUU<C-v>jlu',
  'vlY', 'vlD', 'vlC!<Esc>', 'vlX', 'vlR!<Esc>', 'vlA!<Esc>', 'vlI!<Esc>', 'vjY<Esc>gv', 'vjD', 'vjDgv', 'vlYgvy', 'VjY', 'VjD', 'VjC!<Esc>', 'VjX', 'VjA!<Esc>', 'VjI!<Esc>',
  '<C-v>jlY', '<C-v>jlD', '<C-v>jlC!<Esc>', '<C-v>jlX', '<C-v>jlA!<Esc>', '<C-v>jlI!<Esc>', '<C-v>jlr!', 'vlrZ', 'Vr-', '<C-v>jlYgv', '<C-v>jlDu', 'vlYp', 'vjYgvD', 'vly', 'vld', 'vlc!<Esc>', 'vlx',
  'vls!<Esc>', 'vlS!<Esc>', 'VjS!<Esc>', '<C-v>jls!<Esc>', '<C-v>jlS!<Esc>', 'vjS!<Esc>gv', 's!<Esc>', 'S!<Esc>', '3s!<Esc>', '2S!<Esc>', 'ds', 'dS', '"as!<Esc>', '3s!<Esc>j.',
  'x', 'X', '$X', '3x', '$3X', 'D', '3D', 'C!<Esc>', '2C!<Esc>', 'Y', '3Y', 'Yp', '"aYjVp', '&', ':s/line/LINE/<CR>j&', ':s/line/LINE/<CR>j3&', 'dx', 'dX', 'dD', 'dC', 'dY', 'd&', '"ax"ap', '"a3x',
  '<Del>', '3<Del>', '<kDel>', 'v<Del>', 'Vj<Del>', '<C-v>jl<Del>', 'vl<kDel>', 'gh<Del>', 'gh<BS>', 'ghl<BS>', 'gH<BS>', 'g<C-h>j<BS>', 'gh<C-h>', 'v<BS>', 'v<C-h>', 'l<C-h>', 'j<BS>', 'd<BS>',
  'gh<C-o>lx', 'gh<C-o>', 'gH<C-o>jd', 'gh<C-o>l<Esc>', 'gh<C-g>', 'gh<C-g><C-g>', 'v<C-g>x', 'V<C-g>', '<C-v><C-g>', 'gh<C-g>d', 'jj<C-o>', '5Gmajj<C-o>', '10G20G<C-o><C-o>', '10G20G2<C-o>', '10G20G<C-o><C-i>',
  '<C-a>', '<C-x>', '3<C-a>', '5<C-x>', 'w<C-a>', '4w<C-a>', '5w<C-a>', '6w<C-x>', '7w<C-a>', '<C-a>.', '3<C-a>.', '<C-a>2.', '<C-x>j.', 'd<C-a>', 'v<C-a>', 'Vj<C-a>', 'Vjg<C-a>', '<C-v>j<C-x>', '10G<C-a>', '"a<C-a>',
  '{', '}', '3}', 'G{', 'G3{', '25G}', '25G{', '45G{', 'd}', 'G d{', 'y}', '15Gd{', 'v}', 'v}d', 'c}!<Esc>', '}}}', '35G{{', '9}', '9{', 'd9}', '"ay}"aP', '`}', '5G}``',
  'ma', 'majj`a', "majj'a", 'm1', 'm!', 'm<Esc>', 'dma', 'mAG`A', "m'G''", 'm`G``', 'm[', 'm]', 'm<', 'm>', 'm"', 'm^', 'm.', 'majjd`a', "majjd'a", 'majjy`a', "majj\"ay'a", 'jjmaggd`a',
  '<C-e>', '<C-y>', '3<C-e>', '3<C-e>2<C-y>', 'd<C-e>', 'G<C-y>', '30G<C-e><C-e>', '<C-l>', 'd<C-l>', '3<C-l>', '<C-g>', '1<C-g>', '2<C-g>', 'd<C-g>', '<C-^>', '1<C-^>', 'd<C-^>', '<C-t>', '2<C-t>', 'd<C-t>',
  'qaxjq', 'qaxjqQ', 'qaxjq3Q', 'qaxjqdQ', 'qa:s/zzz/y/<CR>q2Q', 'qaxjqu@a', 'qbxjqqaXjqQ',
  ',c', '3,c', '3,c,c', 'd,c', '2d3,c', '3d,c', 'd2,c', 'v,c', 'v3,c', '3,c5,c', '"a4,c', '4"a,c', '2"a3d5,c', '3<Esc>,c', '3d<Esc>,c', '10,c0', '0,c',
  'd,o', 'y,o', 'g~,o', 'gU,o', 'g?,o', '>,o', '=,o', 'gq,o', '!,o<Esc>', 'zf,o', 'g@,o', 'c,o', 'd,oy,o', ',o', 'dd,o', 'ddy,o',
  'dd', '3dd', 'yy', '2yyP', 'cc!<Esc>', '>>', '3<<', 'g~~', 'gUU', 'g??', 'g?g?', 'dvd', 'd<C-v>d', 'dVd', '==', 'gqq', 'zfzf', 'd_', '3d_', 'y_', 'c_!<Esc>', '60Gdd', '59G3dd', 'gUgU', 'gugu', '!!cat<CR>',
  '5|', '|', '99|', 'd5|', '21G5|', '21G2|', '0', '^', '21G^', '21G0', 'd0', '$d^', '<Home>', '<C-Home>', '30G<C-Home>', 'd<C-Home>', '<kHome>', 'G', 'gg', '7G', '99G', '0G', 'dG', '30Gdgg', '30GyG', '<C-End>',
  'b', 'B', '$b', '$B', '3b', '$3B', 'db', '$dB', '2Gb', '11Gb', 'gg0b', 'w', '$w', 'e', 'ge', '(', ')', '3)', 'G(', 'd)', 'd(', '10G)', '11G(', 'y)', 'G$)', 'v)d', 'c)!<Esc>',
  '%', '50%', '100%', '1%', '101%', '0%', 'd50%', '33%', 'y10%', '99%', 'v25%d',
  '$', '2$', '99$', 'd$', 'd2$', 'v$y', '<C-v>j$d', '10G$', '21G$', 'y$', '$$', '<End>', 'j', '3j', '99j', 'dj', '+', '3+', '<CR>', '2<CR>', 'd<CR>', '<Down>', '<C-n>', '<C-j>', '<NL>', 'G<CR>', 'Gj', 'd99j',
  '/alpha<CR>', '/alpha<CR>n', '/alpha<CR>N', '/alpha<CR>3n', '?beta<CR>', '?beta<CR>n', '/nomatch<CR>', 'd/line 05<CR>', 'y?alpha<CR>', '/alpha/e<CR>', '/alpha/+1<CR>', 'd/alpha/+1<CR>', '/line 60<CR>n',
  '/word/e<CR>Gn', 'n', 'N', '/<CR>', '/alpha<Esc>', 'd/<Esc>', 'g?/alpha<CR>', 'g??', 'g?g?', 'v/beta<CR>d', '/\\(<CR>', '3/alpha<CR>', '/$<CR>', 'G/alpha<CR>', ':set nowrapscan<CR>G/alpha<CR>',
  'fa', '2fa', 'Fa', '$Fa', 'ta', 'Ta', '$Ta', 'fz', 'dfa', 'dta', 'd2fa', 'yFa', 'fa;', 'fa,', 'ta;', 'ta;;', '$Ta,', 'vfad', 'vtad', 'f<Up>', 'f<Esc>', 'd;', 'fa;.', 'dfa.', '21Gft', '21Gdft', '21Gtt',
  'Rxyz<Esc>', '3Rab<Esc>', 'gRxyz<Esc>', '21GgRab<Esc>', 'vjR!<Esc>', 'vjR!<Esc>gv', '<C-v>jlR!<Esc>', 'dR', 'grx', '3grx', 'gr<C-v>065', 'gr<CR>', 'vjgrx', '21Ggrx', 'dgr', 'gr<Esc>', 'Rx<Esc>.', 'grx.',
  "majj'a", 'majj`a', "majjg'a", 'majjg`a', "'z", '`z', "d'z", "majjd'a", 'majjy`a', "g'z", '5Gx10Gxg;', '5Gx10Gxg;g;', '5Gx10Gxg;g;g;', '5Gx10Gxg;g,', 'g;', 'g,', '5Gx3g;', 'dg;', '10G20G<C-o>', '10G20G<C-o><Tab>',
  '<Tab>', '<C-o>', '9<C-o>', 'd<C-o>', '<C-Tab>', "5Gma10G1'a", '5Gma10G1`a', "''", '``', "5G10G''", '5G10G``', "'[", "']", '`<', "vj<Esc>'<", 'vj<Esc>`>',
  '"ayy', '"Ayy', '"_dd', '"1p', '"=1+1<CR>p', '"=<Esc>', '"!', '"<Esc>', '3"ayy', '"a3yy', '2"a3yy', '"a"byy', 'd"ad', '"%p', '"/p', '"-p', '"*yy', '"+yy', '"0p', '"ap', '"zP',
  'gh<C-r>ax', 'gh<C-r>"x', 'gh<C-r>!x', 'gH<C-r>a!<Esc>', 'x<C-r>', 'xu<C-r>', 'xxuu2<C-r>', 'd<C-r>', '<C-r>', 'xU', 'xxU', 'xxUU', 'U', 'dU', 'gUU', 'vU', 'gUiwU', 'xjU',
  '~', '3~', '$~', '$3~', 'v~', '~.', '3~.', 'd~', 'g~w', 'g~~', ':set tildeop<CR>~w', ':set tildeop<CR>~~', ':set tildeop<CR>3~l', ':set nowrap<CR>$~',
  '.', 'x.', 'x3.', '3x.', 'dw.', 'dw3.', 'ix<Esc>.', '3.', 'd.', 'A!<Esc>j.', 'x..', 'cwnew<Esc>w.', '"add"aP.', 'yyp.', '>>.', 'J.', 'rx.', 'x2.3.',
  '<C-\\><C-n>', '<C-\\><C-g>', 'd<C-\\><C-n>', 'v<C-\\><C-n>', 'vj<C-\\><C-g>', '<C-\\>x', 'd<C-\\>x', 'gh<C-\\><C-n>', '3<C-\\><C-n>x',
  '<C-w>s', '<C-w>v', '<C-w>n', '2<C-w>s', '<C-w>s<C-w>j', '<C-w>s<C-w>c', 'd<C-w>s', '<C-w>:echo 1<CR>', '<C-w><Esc>', '<C-w>x', '<C-w>3_', '3<C-w>_', '<C-w>z', '<C-w>o',
  '<Select>', 'v<Select>', 'vj<Esc><Select>', 'vj<Esc>gv', 'V<Select>x',
  'h', 'l', '3h', '3l', '$l', '$3l', '0h', '2G0h', '2G03h', '<Space>', '$<Space>', '$3<Space>', '<BS>', '2G0<BS>', '2G03<BS>', '2G0<C-h>', '<Left>', '2G0<Left>', '<Right>', '$<Right>', '$2<Right>',
  '2G0dh', '2G0d<BS>', '2G0c<BS>!<Esc>', '2G0d3<BS>', '2G0d<Left>', '$dl', '$d<Space>', '$d2<Space>', '$c<Space>!<Esc>', '$d<Right>', '10G0d<BS>', '11Gd<BS>', '10Gd<Space>', '9G$d2<Space>', '9G$y3<Space>',
  'vl', 'v$l', 'v$ll', 'v$3ly', 'v$<Space>y', 'v$<Right>d', '$vhhy', '2G0vhy', '2G0v<BS>d', '10Gvly', '10Gv<Space>y', '<C-v>$ly', 'gh$<Right>', '60G$l', '60G$<Space>', 'gg0<BS>', 'gg0h',
  '<C-Left>', '$<C-Left>', '<C-Right>', '<S-Left>', '$<S-Left>', '<S-Right>', 'd<C-Right>', '$d<S-Left>', '3<C-Right>',
  'onew<Esc>', 'Onew<Esc>', '3onew<Esc>', '2Onew<Esc>', 'o<Esc>', 'Gonew<Esc>', 'ggOnew<Esc>', 'onew<Esc>.', 'onew<Esc>u', 'do', 'vjo', 'vjO', '<C-v>jlO', '<C-v>jlo', '25Gonew<Esc>', '25GOnew<Esc>', '45Gonew<Esc>',
  'J', '3J', 'gJ', '3gJ', 'GJ', 'G3J', '59G3J', '59GJ', '99J', 'vjJ', 'VjjgJ', 'J.', '3J.', 'gJ.', 'dJ', '10GJ', '9G3J', '20GJ', '20GgJ', '"aJ',
  'qaxq@a', 'qaxq@@', 'qaxq3@a', 'qaxqu@a', 'qaxq@a@@', '@a', '@z', '@=', '@=<Esc>', '@="x"<CR>', '2@="x"<CR>', 'qaxqd@a', '@:', ':s/line/L/<CR>j@:', 'qaq', 'qAxq', 'q1xq@1', 'q!', 'q<Esc>', 'dq', 'gqq', 'gqgq', '3gqq',
  'ix<Esc>ggjgiy<Esc>', 'gi!<Esc>', 'ix<Esc>ddgi!<Esc>', '$ix<Esc>Dgi!<Esc>', 'Aend<Esc>ggjgi!<Esc>', 'dgi', 'g_', '3g_', 'dg_', 'yg_', 'vg_y', '21Gg_', '10Gg_', '99g_', 'cg_!<Esc>', ':s/$/   /<CR>g_', ':s/$/   /<CR>vg_y',
  'A!<Esc>', '10GA!<Esc>', '3A!<Esc>', 'A!<Esc>.', '$A!<Esc>', 'I!<Esc>', 'a!<Esc>', 'i!<Esc>', '3i!<Esc>', 'i<C-o>x!<Esc>', 'a<C-o>.!<Esc>', 'xa<C-o>.!<Esc>', 'i<C-o>rZ!<Esc>', 'i<C-o>A!<Esc>',
  '<C-d>', '<C-u>', '<C-d><C-u>', '3<C-d>', '3<C-d><C-d>', 'G<C-u>', 'd<C-d>', '99<C-d>', '<C-d><C-d><C-u>', 'p', 'P', 'yyp', 'yy3p', 'yyP', 'dwp', 'dwP', 'yyjp.', 'ylvp', 'yyVp', 'ddgp', 'ddgP', '"ayy"ap',
  '<C-q>', '<C-s>', 'd<C-q>', '3<C-s>x', '<C-k>', '<Ignore>x', '<Nop>', '<Ins>!<Esc>', '<kInsert>!<Esc>', '<kEnd>', '<kHome>', '<Find>', '<Select>',
}
local prompt_keys = {['<C-a>'] = true, ['<C-x>'] = true, ['3<C-a>'] = true, ['d<C-a>'] = true, ['v<C-a>'] = true, ['x'] = true, ['ds'] = true, ['dS'] = true}
local quickfix_keys = {['<CR>'] = true, ['2<CR>'] = true, ['d<CR>'] = true, ['j'] = true, ['+'] = true, ['G<CR>'] = true, ['<Down>'] = true, ['3j'] = true, ['Rxyz<Esc>'] = true, ['grx'] = true, ['x'] = true, ['~'] = true}
local names = {}
for name in pairs(setups) do names[#names + 1] = name end
table.sort(names)
for si, name in ipairs(names) do
  for ki, k in ipairs(keys) do
    -- In a prompt buffer only the commands that check for it; keys that start Insert mode there wait for input.
    local wanted = name == 'plain' or (ki + si) % 3 == 0
    if name == 'prompt' then wanted = prompt_keys[k] == true end
    if name == 'quickfix' then wanted = quickfix_keys[k] == true end
    if wanted then
      if vim.env.REOVIM_TRACE then vim.fn.writefile({name .. ' ' .. k}, vim.env.REOVIM_TRACE, 'a') end
      local ok, value = pcall(function()
        fresh(setups[name])
        vim.cmd('messages clear')
        local fed, err = pcall(vim.api.nvim_feedkeys, t(k), 'tx', false)
        local s = state()
        s[#s + 1] = fed or tostring(err)
        s[#s + 1] = vim.fn.execute('messages'):sub(1, 300)
        return s
      end)
      report[#report + 1] = {('[%s] %s'):format(name, k), hex((vim.inspect({ok, value}):gsub('0x%x+', '0x?'):gsub('%d+ seconds? ago', 'N seconds ago'):gsub('%d%d:%d%d:%d%d', 'HH:MM:SS')))}
    end
  end
end
-- PR 7 handoff cases. Each starts in a regular buffer with explicit options.
for _, case in ipairs({
  {'set cpo+=_', 'cwX<Esc>'},
  {'set cpo-=_', 'cwX<Esc>'},
  {'set cpo+=_', 'ecWX<Esc>'},
  {'set cpo-=_', 'ecWX<Esc>'},
  {'set selection=inclusive', '<C-v>2j3lO'},
  {'set selection=exclusive', '<C-v>2j3lOo'},
  {'set whichwrap+=~', '$3~'},
  {'set whichwrap-=~', '$3~'},
  {'set modifiable', 'vll<C-c>'},
  {'set modifiable', 'd<C-c>'},
  {'set modifiable', 'vll<Esc>jVjgv'},
  {'set modifiable', 'vll<Esc>jVjgvgv'},
}) do
  fresh(case[1])
  vim.api.nvim_feedkeys(t(case[2]), 'tx', false)
  report[#report + 1] = {table.concat(case, ' '), hex(vim.inspect(state()))}
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
