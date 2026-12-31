-- gq/gw, auto-wrap while typing, 'formatoptions' flags, 'formatexpr' and textwidth computation.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, hex(vim.inspect({ok, value}))}
end
local function buf(text)
  vim.cmd('silent! %bwipeout!')
  vim.cmd('enew')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
  vim.bo.undolevels = vim.bo.undolevels
end
local function state()
  return {vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getpos('.'), vim.fn.getpos("'["), vim.fn.getpos("']"), vim.fn.mode()}
end
local function keys(label, k)
  record(label, function()
    vim.v.errmsg = ''
    local out = vim.fn.execute('normal ' .. vim.api.nvim_replace_termcodes(k, true, true, true), 'silent!')
    local err = vim.v.errmsg; vim.v.errmsg = ''
    return {out, err, state()}
  end)
end
local prose = {
  'The quick brown fox jumps over the lazy dog and keeps running through the field until night.',
  'Second line of the same paragraph that is also fairly long, e.g. it goes on and on. A b c d e f g.',
  'short',
  '',
  '    Indented paragraph starts here and continues for a while so that it must wrap somewhere.',
  '  with a different second-line indent that should be used with the 2 flag in formatoptions.',
  '',
  '1. First numbered item with enough words to need wrapping at the chosen text width value.',
  '2. Second item.',
  '   continuation of the second item that is long enough to wrap around once or twice.',
  '',
  'trailing white paragraph line one ',
  'continues here because of the space ',
  'and ends here',
  'new paragraph without trailing white before it',
}
local code = {
  '// A line comment that is long enough to be wrapped by the formatter when asked to.',
  '// It continues on a second comment line and should be joined with the first one.',
  'int x = 1; // trailing comment after code that is rather long and might be wrapped too',
  '// next comment line following code with a trailing comment',
  '/* A block comment that starts here and is long enough to require wrapping by gq.',
  ' * middle part of the block comment with more words to fill the line.',
  ' */',
  '# hash comment one that is long enough to wrap around the text width we have chosen.',
  '# hash comment two',
  '',
  '// 1. numbered item inside a comment that is long enough to be wrapped by the formatter.',
  '//    continuation of it',
  '> quoted text line that is long enough to be wrapped by the formatter when asked to do so.',
  '> > nested quote that is also long enough to be wrapped by the formatter when asked to.',
  'no leader line that follows the quoted text and is long enough to wrap around the width.',
}
local cjk = {
  '这是一个很长的中文句子，用来测试多字节字符的换行功能是否正确工作，包括标点符号。',
  'Mixed 中文 and English words together 在同一行里面 to test breaking behaviour here。',
  '日本語の文章もテストします。「括弧」や、句読点の処理を確認するための長い行です。',
  'aaaa bbbb（cccc）dddd 、eeee ffff。gggg hhhh',
}
local fos = {'tcq', 'tcqn', 'tcq2', 'tcqw', 'tcq1', 'tcqp', 'tcqj', 'q', 't', 'c', 'tcqmM', 'tcqmB', 'tcqm]', 'tcqb', 'tcqv', 'tcql', 'tcqro', 'tcqn2w1jp', ''}
for _, fo in ipairs(fos) do
  for _, tw in ipairs({30, 12, 0}) do
    for _, item in ipairs({{'prose', prose}, {'code', code}, {'cjk', cjk}}) do
      local name, text = item[1], item[2]
      local tag = ('fo=%s tw=%d %s '):format(fo, tw, name)
      local function setup()
        buf(text)
        vim.bo.formatoptions = fo; vim.bo.textwidth = tw; vim.bo.autoindent = true
        vim.bo.comments = 's1:/*,mb:*,ex:*/,://,b:#,n:>,fb:-'
        vim.o.columns = 60
      end
      setup(); keys(tag .. 'gqG', 'gggqG')
      if tw ~= 0 then
        setup(); keys(tag .. 'gqq', 'gqq'); setup(); keys(tag .. 'gqap', '5Ggqap'); setup(); keys(tag .. 'gwG', '2G10lgwG')
        setup(); keys(tag .. 'Vgq', 'ggVjjgq'); setup(); keys(tag .. 'gq3j', '8Ggq3j'); setup(); keys(tag .. 'gqgq.', 'gqgqj.')
        setup(); keys(tag .. 'undo', 'gggqGu')
      end
    end
  end
end

-- Typing in Insert / Replace / Virtual Replace mode.
local typing = {
  'A more words typed here to pass the margin easily<Esc>',
  'A<Space>x<Space>y z. Abc. D e f g h i j k l m n o p<Esc>',
  '3GA and this short line grows until it must be broken somewhere soon<Esc>',
  'ggOnew first line typed from scratch with a number of words in it<Esc>',
  '8GA more text for the numbered item so that it wraps with list indent<Esc>',
  '5GA appended to the indented paragraph to make it wrap again please<Esc>',
  'gg10lRreplaced text that is long enough to wrap around the margin twice at least<Esc>',
  'gg10lgRvirtual replace text that is long enough to wrap around the margin twice at least<Esc>',
  '5GgRxx yy zz aa bb cc dd ee ff gg hh ii jj kk ll mm nn oo pp<Esc>',
  'ggA<C-v>u4e2d<C-v>u6587<C-v>u4e2d<C-v>u6587<C-v>u3002<C-v>u4e2d<C-v>u6587<C-v>uff0c<C-v>u4e2d<Esc>',
  'ggI// <Esc>A plus more comment words typed in order to wrap the comment line<Esc>',
  '12GA<Space>w<Space>continues typing with trailing white handling here<Esc>',
  'gg$i inserted in the middle of things, not at the end of the line<Esc>',
  'ggA x<BS><BS> y z aa bb cc dd ee ff<Esc>',
  'Go<Tab>tab indented line that is long enough to need wrapping when typed<Esc>',
}
for _, fo in ipairs({'tcq', 'tcqn', 'tcq2', 'tcqw', 'tcqa', 'tcqaw', 'tcqan', 'ca', 'tcq1', 'tcqp', 'tcqb', 'tcqv', 'tcql', 'tcqm', 'tcqm]', 'tcqro', 'cq', ''}) do
  for _, ai in ipairs({true, false}) do
    for i, k in ipairs(typing) do
      buf(prose)
      vim.bo.formatoptions = fo; vim.bo.textwidth = 28; vim.bo.autoindent = ai
      vim.bo.comments = 's1:/*,mb:*,ex:*/,://,b:#,n:>,fb:-'
      keys(('type fo=%s ai=%s #%d'):format(fo, ai, i), k)
    end
  end
end
-- Auto-format deletes and joins.
for _, fo in ipairs({'tcqa', 'tcqaw', 'tcqa1', 'tcqan2'}) do
  for i, k in ipairs({'ggdw', 'gg3x', '2Gdd', 'ggJ', '5Gxxxx', 'ggA<BS><BS><BS><Esc>', '2GI<BS><Esc>', 'ggdwu', '12GA<Esc>x', '13Gix<Esc>', 'ggcwreplacement word<Esc>', 'gg$a z<Esc>', '8G0i<Space><Esc>'}) do
    buf(prose)
    vim.bo.formatoptions = fo; vim.bo.textwidth = 28; vim.bo.autoindent = true
    keys(('auto fo=%s #%d'):format(fo, i), k)
  end
end

-- Other option interactions.
local function variant(label, set)
  buf(prose); vim.bo.formatoptions = 'tcqn'; vim.bo.textwidth = 30; vim.bo.autoindent = true
  set()
  keys(label .. ' gqG', 'gggqG')
  buf(prose); vim.bo.formatoptions = 'tcqn'; vim.bo.textwidth = 30; vim.bo.autoindent = true
  set()
  keys(label .. ' type', 'ggA and more and more words typed here to wrap the text<Esc>')
end
variant('paste', function() vim.o.paste = true end); vim.o.paste = false
variant('linebreak', function() vim.wo.linebreak = true end)
variant('lisp', function() vim.bo.lisp = true end)
variant('cindent', function() vim.bo.cindent = true end)
variant('indentexpr', function() vim.bo.indentexpr = '3'; vim.bo.cindent = true end)
variant('smartindent', function() vim.bo.smartindent = true end)
variant('flp', function() vim.bo.formatlistpat = [[^\s*[-*]\s\+]] end)
variant('noexpandtab ts', function() vim.bo.tabstop = 4; vim.bo.shiftwidth = 4 end)
variant('lockmarks', function() vim.cmd('lockmarks normal! 3Gma') end)
variant('showmode', function() vim.o.showmode = true end)
variant('joinspaces', function() vim.o.joinspaces = true end)
variant('report', function() vim.o.report = 0 end); vim.o.report = 2
record('lockmarks gq', function()
  buf(prose); vim.bo.textwidth = 30
  vim.cmd('normal! 2Gyy'); vim.cmd('lockmarks normal! gggqG')
  return state()
end)

-- wrapmargin / textwidth computation (comp_textwidth).
for _, o in ipairs({{wm = 10, nu = false, rnu = false, fdc = '0', scl = 'no', cols = 60}, {wm = 10, nu = true, rnu = false, fdc = '0', scl = 'no', cols = 60},
                    {wm = 5, nu = false, rnu = true, fdc = '3', scl = 'yes', cols = 50}, {wm = 70, nu = true, rnu = true, fdc = 'auto:2', scl = 'yes:2', cols = 60},
                    {wm = 0, nu = false, rnu = false, fdc = '0', scl = 'no', cols = 40}, {wm = 0, nu = true, rnu = false, fdc = '2', scl = 'no', cols = 200},
                    {wm = 3, nu = false, rnu = false, fdc = '0', scl = 'number', cols = 30}}) do
  local tag = ('wm=%d nu=%s rnu=%s fdc=%s scl=%s cols=%d '):format(o.wm, o.nu, o.rnu, o.fdc, o.scl, o.cols)
  local function setup()
    buf(prose); vim.o.columns = o.cols
    vim.bo.formatoptions = 'tcq'; vim.bo.textwidth = 0; vim.bo.wrapmargin = o.wm
    vim.wo.number = o.nu; vim.wo.relativenumber = o.rnu; vim.wo.foldcolumn = o.fdc; vim.wo.signcolumn = o.scl
  end
  setup(); keys(tag .. 'gqG', 'gggqG')
  setup(); keys(tag .. 'type', 'ggA and more and more words typed here to wrap the text<Esc>')
  setup(); vim.cmd('vsplit'); keys(tag .. 'vsplit gqG', 'gggqG'); vim.cmd('only')
end
vim.o.columns = 60
record('cmdwin wrapmargin', function()
  buf({''}); vim.o.wrapmargin = 20; vim.o.formatoptions = 'tcq'
  local keys_ = vim.api.nvim_replace_termcodes('q:ilet g:x = "aaa bbb ccc ddd eee fff ggg hhh iii jjj kkk lll mmm nnn"<Esc>:let g:cmdwin = getline(1, "$")<CR>:q<CR>', true, true, true)
  vim.api.nvim_feedkeys(keys_, 'ntx', false)
  local out = vim.g.cmdwin
  vim.o.wrapmargin = 0
  return out
end)

-- 'formatexpr'.
vim.cmd([=[
function! FexZero() abort
  let g:fex = get(g:, 'fex', []) + [[v:lnum, v:count, v:char, mode()]]
  return 0
endfunction
function! FexOne() abort
  let g:fex = get(g:, 'fex', []) + [[v:lnum, v:count, v:char]]
  return 1
endfunction
function! FexEdit() abort
  let g:fex = get(g:, 'fex', []) + [[v:lnum, v:count, v:char]]
  if v:char != '' | return 1 | endif
  call setline(v:lnum, toupper(getline(v:lnum)))
  setlocal formatexpr=
  return 0
endfunction
function! FexThrow() abort
  throw 'fex failed'
endfunction
]=])
for _, fex in ipairs({'FexZero()', 'FexOne()', 'FexEdit()', 'FexThrow()', 'undefined_fex()', '1 +', '2'}) do
  for i, k in ipairs({'gggqG', '2Ggqq', 'ggVjgq', '5Ggwap', 'ggA and more and more words typed here to wrap the text<Esc>', 'gg3gqq'}) do
    buf(prose); vim.bo.formatoptions = 'tcq'; vim.bo.textwidth = 30; vim.bo.formatexpr = fex; vim.g.fex = {}
    keys(('fex=%s #%d'):format(fex, i), k)
    record(('fex=%s #%d calls'):format(fex, i), function() return {vim.g.fex, vim.bo.formatexpr, vim.v.char, vim.v.lnum, vim.v.count} end)
  end
end
record('fex modeline sandbox', function()
  vim.fn.writefile({'aaa bbb ccc ddd eee fff ggg hhh iii jjj kkk', '# vim: set fex=execute("let\\ g:pwned=1") tw=10:'}, 'fex_modeline.txt')
  vim.o.modeline = true; vim.o.modelineexpr = true; vim.g.pwned = nil
  vim.cmd('silent! %bwipeout!'); vim.cmd('edit fex_modeline.txt')
  local out = vim.fn.execute('normal gggqq', 'silent!')
  local err = vim.v.errmsg; vim.v.errmsg = ''
  return {out, err, vim.g.pwned, vim.fn.getline(1, '$'), vim.bo.formatexpr}
end)

vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
