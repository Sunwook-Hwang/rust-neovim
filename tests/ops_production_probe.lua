-- Operators from ops.c: shift, delete, replace, case, block insert/append,
-- change, join, increment, g?, g CTRL-G, :, g@.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, hex(vim.inspect({ok, value}))}
end
local function t(s) return vim.api.nvim_replace_termcodes(s, true, true, true) end
local base = {
  'alpha beta gamma delta', '\tindented with tab', '    four spaces here', '', '#define MACRO 1',
  'x = 0x0f + 007 - 12 + 0b101 a9 -3', 'short', 'a much longer line with many words in it, really', '  /* comment one */',
  '  // comment two', '  // comment three', 'tab\there\tand\tthere', 'wide 한글 문자 mixed ｆｕｌｌ', 'ÄÖÜ äöü ß éè', 'last line.',
}
local optsets = {
  {}, {shiftwidth = 4, shiftround = true}, {shiftwidth = 0, tabstop = 4}, {vartabstop = '2,4,8', shiftwidth = 0}, {vartabstop = '3,5', shiftwidth = 0, shiftround = true},
  {expandtab = true, shiftwidth = 3}, {virtualedit = 'all'}, {virtualedit = 'block'}, {selection = 'exclusive'}, {cindent = true}, {smartindent = true},
  {joinspaces = true}, {formatoptions = 'jtcq', comments = 's1:/*,mb:*,ex:*/,://'}, {nrformats = 'alpha,octal,hex,bin'}, {nrformats = 'unsigned'}, {nrformats = 'blank'},
  {formatoptions = 'M'}, {formatoptions = 'B'}, {formatoptions = 'MB', joinspaces = true},
  {tildeop = true}, {cpoptions = 'aABceFs_$'}, {cpoptions = 'aABceFs_Jv'}, {report = 0}, {startofline = false}, {autoindent = true, textwidth = 20},
}
local keys = {
  '>>', '<<', '3>>', '2G<<', '2G>j', 'Vjj>', 'Vjj<', '5G>>', '5G<<', '3G<C-v>jjl>', '3G<C-v>jj$<', '2Gl<C-v>jj2>', '12G<C-v>j$3<', '>ip', '3>>..', 'gg>G', 'gg>G<G',
  'dd', '3dd', 'dw', 'd$', 'dj', 'dG', 'dgg', 'x', '5x', 'X', 'D', 'dvj', 'dVw', 'd<C-v>jl', 'wd<C-v>jje', '12G<C-v>j$d', '13Gl<C-v>jld', 'vjd', 'Vd', '4Gdd', 'ggVGd', '"add"ap"Add', '"_dd', 'dip', '$dl', '0d0', 'd/gamma<CR>', '8Gwdt,',
  'rx', '3rx', 'r<CR>', '3r<CR>', 'vjrx', '<C-v>jjlrx', '<C-v>jj$r-', '12G<C-v>j$rz', '13Gl<C-v>jr<Tab>', 'Vr.', '13Glrb', '14Grx', '2Gr<Space>', 'r<C-v><Tab>', 'r<C-e>', '4Grx', '$3rx',
  '~', '5~', 'g~w', 'g~~', 'gUU', 'guu', 'gUiw', 'vjg?', 'g??', '<C-v>jjl~', '<C-v>jj$U', 'Vu', '14GgUU', '14Gg~~', '13GgUU', 'g~G', '$~', '4G~', 'vU', 'wviwu',
  '<C-v>jjIXY<Esc>', '<C-v>jj$AZZ<Esc>', 'l<C-v>jjAmid<Esc>', '3G<C-v>jjI <Esc>', '12G<C-v>jlI|<Esc>', '12Gll<C-v>jA|<Esc>', '13Gl<C-v>jIq<Esc>', '<C-v>3jlcNEW<Esc>', '<C-v>jj$cEND<Esc>', '12G<C-v>j$cT<Esc>', 'vjcrep<Esc>', 'Vjcline<Esc>',
  'cwfoo<Esc>', 'cc<Esc>', 'C<Esc>', '2Gccx<Esc>', 'c$<Esc>', 'cjboth<Esc>', '3cwthree<Esc>', 's!<Esc>', 'S<Esc>', '4G<C-v>jIa<Esc>', '<C-v>4jI<Esc>', '7G<C-v>j$Aend<Esc>', '<C-v>jjIa<CR>b<Esc>', '3G<C-v>jjlIt<Esc>u',
  '13GJ', ':13s/^wide //<CR>12GJ', ':13s/^wide //<CR>:12s/$/글/<CR>12GJ', ':13s/^wide //<CR>:12s/$/글 /<CR>12GJ', '12G3J',
  'Vjd.', 'vjd.', 'wvld.', '<C-v>jld.', '<C-v>j$d.', 'Vj>.', 'vjy.', 'viwrx.', 'Vjg~.', '<C-v>jlIab<Esc>j.', 'v$d', 'v$y', 'v$hd', 'vj$y', 'yvj', 'yVw', 'y<C-v>jl', 'dv$', 'cvjX<Esc>', '2vd', '5Gv2ld3G1v.',
  'zfjzc', 'zfjzcdd', 'zfjzcjdd', 'zfjzcyyP', 'zfjzc>>', 'Vjzf', 'zfjzd', 'zfjzD', 'zfjjzfjzCzO', 'zfjzcJ', 'zfjzc!!tr a-z A-Z<CR>', 'VjzfzcVzo', 'zfjzcVzd', 'zfjzczFj',
  'gHx', 'ghlx', 'ghlly', 'gHd', 'gh<C-o>d', 'g<C-h>jx', '/a<CR>cgnX<Esc>.', '/a<CR>dgn.', '/a<CR>gUgn..', 'vjg@', 'd/gam<CR>.', 'd?alp<CR>', 'd:2<CR>', 'y:3<CR>p', 'd<Cmd>normal! j<CR>', 'gqap', 'gwj', '=ip', 'Vj=', 'v<Esc>d', 'vd', 'G$vd', '4Gvd', '4GVd', '4Gvy',
  'J', '3J', 'gJ', '3gJ', 'VjjJ', '8GJ', '9GJ', '9G3J', '10GJ', '3GJ', '4GJ', '3G3J', '14GJ', 'GJ', 'VGJ', '2GgJ', '9GgJ', ':2,5j<CR>', ':2,5j!<CR>', ':9,11j<CR>', '6G$J', '6GJ', '7GJJJ',
  '6G<C-a>', '6G<C-x>', '6G5<C-a>', '6Gw<C-a>', '6G3w<C-a>', '6G4w<C-x>', '6G6w<C-a>', '6G7w<C-a>', '6G$<C-a>', '6G$<C-x>', '6G8w20<C-x>', '6GV<C-a>', '6GV3<C-x>', '5GVjjg<C-a>', '5GVjjg<C-x>', '6Gf9<C-a>', '6G0vf+<C-a>', '6G<C-v>j$<C-a>',
  '6Gfa<C-a>', '6Gfa<C-x>', '6Gf7<C-a>', '6Gf7100<C-a>', '6Gfbl<C-a>', '6Gfbl9<C-a>', '6Gfx<C-a>', '6Gfx99999999999999999999<C-a>', '6G$3<C-a>', '<C-a>', '4G<C-a>', '5G$<C-x><C-x>', '6Gw17<C-a>', '6Gw<C-x>.',
  'g<C-g>', 'vjg<C-g>', '<C-v>jj$g<C-g>', 'Vjg<C-g>', '13Gg<C-g>', 'G$g<C-g>', '4Gg<C-g>', '12Gvjg<C-g>', '12G<C-v>jlg<C-g>', 'ggVGg<C-g>',
  '!!tr a-z A-Z<CR>', '!jsort<CR>', 'Vjj:s/a/A/g<CR>', '3:<C-u>echo 1<CR>', ':2,3><CR>', ':2,3<<<CR>', ':3>>>><CR>', '==', '=j', 'gqq', 'gqj', 'gww', 'zfjzo', 'yy', 'yw', 'y$', 'yjP', '<C-v>jly$p', 'vjyP', 'ylvp',
}
local function fresh(o)
  vim.cmd('silent! %bwipeout!'); vim.cmd('enew')
  vim.cmd('set shiftwidth& shiftround& tabstop& vartabstop& expandtab& virtualedit& selection& joinspaces& formatoptions& comments& nrformats& tildeop& cpoptions& report& startofline& textwidth& autoindent& cindent& smartindent&')
  for k, v in pairs(o) do vim.o[k] = v end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, base)
  vim.fn.setreg('"', ''); vim.fn.setreg('a', ''); vim.v.errmsg = ''
  vim.cmd('normal! gg0')
end
local function state()
  return {vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getcurpos(), vim.fn.getreg('"'), vim.fn.getregtype('"'), vim.fn.getpos("'["), vim.fn.getpos("']"),
          vim.fn.getpos("'<"), vim.fn.getpos("'>"), vim.v.errmsg, vim.fn.mode(), vim.fn.getreg('a'), vim.fn.getreg('1'), vim.fn.getreg('-')}
end
local order = {'shiftwidth', 'shiftround', 'tabstop', 'vartabstop', 'expandtab', 'virtualedit', 'selection', 'cindent', 'smartindent', 'joinspaces', 'formatoptions', 'comments', 'nrformats', 'tildeop', 'cpoptions', 'report', 'startofline', 'autoindent', 'textwidth'}
for oi, o in ipairs(optsets) do
  local name = {}
  for _, k in ipairs(order) do if o[k] ~= nil then name[#name + 1] = k .. '=' .. tostring(o[k]) end end
  for ki, k in ipairs(keys) do
    -- every key under the default options, a rotating third of them elsewhere
    if oi == 1 or (ki + oi) % 3 == 0 then
      record(('[%s] %s'):format(table.concat(name, ','), k), function()
        fresh(o)
        local ok, err = pcall(vim.cmd, 'silent normal ' .. t(k))
        local s = state()
        s[#s + 1] = ok or tostring(err)
        s[#s + 1] = vim.fn.execute('1messages'):sub(1, 200)
        vim.cmd('messages clear')
        return s
      end)
    end
  end
end
-- g CTRL-G / g@ / messages without :silent
for i, k in ipairs({'g<C-g>', 'vjg<C-g>', '<C-v>jj$g<C-g>', '3>>', 'Vjj<', '5dd', '3J', 'ggVG>'}) do
  record('msg #' .. i .. ' ' .. k, function()
    fresh({report = 0}); vim.cmd('messages clear')
    pcall(vim.cmd, 'normal ' .. t(k))
    return {vim.fn.execute('messages'), vim.api.nvim_buf_get_lines(0, 0, -1, false)}
  end)
end
-- g CTRL-G and wordcount() under file-format options; both go through cursor_pos_info()
local gkeys = {'g<C-g>', 'vjg<C-g>', '<C-v>jj$g<C-g>', 'Vjg<C-g>', '13Gg<C-g>', 'G$g<C-g>', '4Gg<C-g>', '12Gvjg<C-g>', '12G<C-v>jlg<C-g>', 'ggVGg<C-g>', '13Gwvlg<C-g>', '2G<C-v>jlg<C-g>', '3Gl<C-v>hjg<C-g>', 'GVg<C-g>', 'Gvg<C-g>'}
local gsets = {{}, {'setlocal fileformat=dos'}, {'setlocal noeol nofixeol'}, {'setlocal bomb'}, {'set selection=exclusive'}, {'set virtualedit=all'}, {'setlocal noeol binary bomb fileformat=dos'}, {'set showbreak=>> cmdheight=2'}}
for si, set in ipairs(gsets) do
  for i, k in ipairs(gkeys) do
    record(('gcg #%d.%d %s'):format(si, i, k), function()
      fresh({}); vim.cmd('set selection& virtualedit& showbreak& cmdheight&')
      for _, c in ipairs(set) do vim.cmd(c) end
      vim.cmd('messages clear')
      pcall(vim.cmd, 'normal ' .. t(k))
      local msgs = vim.fn.execute('messages')
      vim.cmd('normal! ' .. t('<Esc>'))
      local motion = k:gsub('g<C%-g>', '')
      if motion ~= '' then vim.cmd('normal! ' .. t(motion)) end
      local mode, wc = vim.fn.mode(), vim.fn.wordcount()
      vim.cmd('normal! ' .. t('<Esc>')); vim.cmd('set selection& virtualedit& showbreak& cmdheight&')
      return {msgs, wc, mode}
    end)
  end
end
record('gcg empty buffer', function()
  vim.cmd('silent! %bwipeout!'); vim.cmd('enew'); vim.cmd('messages clear')
  pcall(vim.cmd, 'normal ' .. t('g<C-g>'))
  return {vim.fn.execute('messages'), vim.fn.wordcount()}
end)
_G.OpLog = {}
function _G.OpFunc(kind) _G.OpLog[#_G.OpLog + 1] = {kind, vim.fn.getpos("'["), vim.fn.getpos("']"), vim.fn.mode()}; return '' end
for i, k in ipairs({'g@w', 'g@j', 'g@@', '3g@l', 'vjg@', '<C-v>jlg@', 'Vg@', 'g@iw.', 'g@$', '2g@2w'}) do
  record('opfunc #' .. i .. ' ' .. k, function()
    fresh({}); _G.OpLog = {}; vim.o.operatorfunc = 'v:lua.OpFunc'
    local ok, err = pcall(vim.cmd, 'silent normal ' .. t(k))
    return {_G.OpLog, vim.fn.getcurpos(), ok or tostring(err), vim.v.errmsg}
  end)
end
for i, f in ipairs({'', 'NoSuchFunc', 'function("tr")', '{a -> execute("let g:opl = a")}'}) do
  record('opfunc set #' .. i, function()
    fresh({}); local ok, err = pcall(function() vim.o.operatorfunc = f end)
    local ok2, err2 = pcall(vim.cmd, 'silent normal g@w')
    return {ok or tostring(err), ok2 or tostring(err2), vim.v.errmsg, vim.g.opl}
  end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
