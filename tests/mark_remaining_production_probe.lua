-- Marks, jump list, last-cursor and mark shifting through user-visible commands.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  local text = vim.inspect({ok, value})
  text = text:gsub('[^%s"\']*/tmp[%w_]+/', '<cwd>/'):gsub('[^%s"\']*/nvim%.[^/]+/[%w_]+/', '<tmp>/')
  report[#report + 1] = {label, hex(text)}
end
local function lines(n, tag)
  local out = {}
  for i = 1, n do out[i] = (tag or 'line') .. ' ' .. i .. ' abcdefghij' end
  return out
end
local function marks()
  local out = {}
  for _, m in ipairs(vim.fn.getmarklist('%')) do out[#out + 1] = m.mark .. '=' .. table.concat(m.pos, ',') end
  for _, m in ipairs(vim.fn.getmarklist()) do
    out[#out + 1] = m.mark .. '=' .. table.concat(m.pos, ',') .. '@' .. vim.fn.fnamemodify(m.file, ':t')
  end
  return out
end
local function state()
  local jumps = {}
  local jl = vim.fn.getjumplist()
  for _, j in ipairs(jl[1]) do jumps[#jumps + 1] = ('%d:%d:%d'):format(j.bufnr, j.lnum, j.col) end
  return {marks(), jumps, jl[2], vim.fn.getpos('.'), vim.fn.bufname('%'), vim.fn.line('w0')}
end
local function run(label, cmd)
  record(label, function()
    local out = vim.fn.execute(cmd, 'silent!')
    local err = vim.v.errmsg; vim.v.errmsg = ''
    return {out, err, state()}
  end)
end
local function keys(label, k)
  record(label, function()
    vim.v.errmsg = ''
    local ok, e = pcall(vim.cmd, 'silent! normal! ' .. vim.api.nvim_replace_termcodes(k, true, true, true))
    local err = vim.v.errmsg; vim.v.errmsg = ''
    return {ok, e, err, state()}
  end)
end
local function fresh(name, n)
  vim.cmd('silent! %bwipeout!')
  vim.cmd('delmarks A-Z0-9')
  vim.cmd('clearjumps')
  vim.cmd('edit ' .. name)
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines(n, name))
  vim.cmd('silent write!')
end

vim.o.encoding = 'utf-8'
vim.o.shada = "'100,f1"
vim.o.hidden = true
vim.o.lines = 12; vim.o.columns = 80

-- Setting marks: m, :mark, :k, setpos.
fresh('one.txt', 40)
vim.fn.cursor(5, 3); keys('ma', 'ma')
vim.fn.cursor(9, 2); keys('mB', 'mB')
vim.fn.cursor(12, 1); run(':mark c', 'mark c')
run(':7mark d', '7mark d')
run(':20k e', '20k e')
run(':kf', '15kf')
run(':mark bad', 'mark !')
run(':k none', 'k')
keys("m'", "m'"); keys('m`', 'm`'); keys('m[', '20Gm['); keys('m]', '22Gm]')
keys('m<', '3Gm<'); keys('m>', '4Gm>'); keys('m bad', 'm!'); keys('m"', 'm"')
record('setpos', function()
  return {vim.fn.setpos("'g", {0, 30, 4, 0}), vim.fn.setpos("'H", {0, 31, 2, 0}), vim.fn.setpos("'z", {0, 99, 1, 0}),
          vim.fn.getpos("'g"), vim.fn.getpos("'H"), vim.fn.getpos("'z"), marks()}
end)
record('nvim_buf_set_mark', function()
  return {vim.api.nvim_buf_set_mark(0, 'h', 33, 2, {}), vim.api.nvim_buf_get_mark(0, 'h'),
          pcall(vim.api.nvim_buf_set_mark, 0, 'i', 999, 0, {})}
end)
run(':marks', 'marks'); run(':marks aB', 'marks aB'); run(':marks zz', 'marks q')

-- Views: scrolled window, mark, jump back with jumpoptions=view.
vim.o.jumpoptions = 'view'
keys('scroll and mark', '25Gzt3jmv')
keys('gg', 'gg'); keys('`v', '`v'); keys("'v", "gg'v")
vim.o.jumpoptions = ''
keys('`v noview', 'gg`v')

-- Jumps to marks and jump list.
keys('`a', '`a'); keys("'a", "'a"); keys('`B', '`B'); keys("'d", "'d"); keys('``', '``'); keys("''", "''")
keys('unset', '`q'); keys('unknown', '`!'); keys('`[', '`['); keys('`]', '`]'); keys('`<', '`<'); keys('`>', '`>')
keys(']`', 'gg]`'); keys("]'", "]'"); keys('[`', 'G[`'); keys("['", "['"); keys('3]`', 'gg3]`')
keys('G', 'G'); keys('gg', 'gg'); keys('30G', '30G'); keys('<C-o>', '<C-o>'); keys('2<C-o>', '2<C-o>'); keys('<C-i>', '<C-i>')
run(':jumps', 'jumps')
run(':clearjumps', 'clearjumps'); run(':jumps empty', 'jumps'); keys('<C-o> empty', '<C-o>')
keys('rebuild jumps', 'G10Ggg20G'); run(':jumps again', 'jumps')

-- Marks in other buffers; fm_getname for current and other files.
vim.cmd('edit two.txt'); vim.api.nvim_buf_set_lines(0, 0, -1, false, lines(10, 'two')); vim.cmd('silent write!')
vim.fn.cursor(4, 2); keys('mC', 'mC'); keys('ma two', '6Gma')
run(':marks two', 'marks'); run(':jumps two', 'jumps')
keys("'B cross", "'B"); run(':marks back', 'marks ABC'); keys('`C cross', '`C')
keys('<C-o> cross', '<C-o>'); keys('<C-i> cross', '<C-i>'); run(':jumps cross', 'jumps')
record('getpos other', function() return {vim.fn.getpos("'B"), vim.fn.getpos("'C"), vim.fn.getpos("'a"), vim.fn.getpos("'A")} end)
record('nvim_get_mark', function() return {vim.api.nvim_get_mark('B', {}), vim.api.nvim_get_mark('C', {}), vim.api.nvim_get_mark('Q', {})} end)
vim.cmd('new'); run(':jumps new window', 'jumps'); vim.cmd('close')
vim.cmd('split'); keys('split jump', 'ggG'); run(':clearjumps split', 'clearjumps'); vim.cmd('wincmd p'); run(':jumps other win', 'jumps'); vim.cmd('only')

-- Marks shifting with line changes.
vim.cmd('buffer one.txt')
run('state before', 'marks')
run(':2delete', '2delete'); run(':5delete (mark a line)', '4delete'); keys("'a deleted", "'a")
run(':10,12delete', '10,12delete'); run(':move', '6,8move 20'); run(':move up', '25,26move 2')
run(':put', '3put =[\'x\',\'y\']'); run(':put!', '1put! =\'top\''); run(':copy', '1,3copy 10')
keys('o', '5Goinserted<Esc>'); keys('O', '5GOabove<Esc>'); keys('J', '7GJ'); keys('3J', '9G3J'); keys('dd', '12Gdd'); keys('3dd', '13G3dd')
keys('p', '14Gp'); keys('P', '2GP'); keys('>>', '15G>>'); keys('u', 'u'); keys('<C-r>', '<C-r>')
run(':g/1/d', 'g/ 1 /d'); run(':sort', '5,15sort!'); run(':normal undo', 'undo')
run(':marks after', 'marks'); run(':jumps after', 'jumps')

-- With closed folds (mark_adjust vs mark_adjust_nofold paths).
fresh('fold.txt', 40)
vim.cmd('5,10fold'); vim.cmd('20,25fold'); vim.cmd('normal! zM')
vim.fn.cursor(7, 1); vim.cmd('normal! mazv'); vim.cmd('normal! zM'); vim.cmd('30mark b'); vim.cmd('22mark c'); vim.cmd('15mark D')
local function folds()
  local out = {}
  for l = 1, vim.fn.line('$') do if vim.fn.foldclosed(l) == l then out[#out + 1] = l .. '-' .. vim.fn.foldclosedend(l) end end
  return out
end
local function frun(label, cmd)
  record(label, function()
    local out = vim.fn.execute(cmd, 'silent!')
    local err = vim.v.errmsg; vim.v.errmsg = ''
    return {out, err, marks(), folds(), vim.fn.line('$')}
  end)
end
frun('fold start', 'marks')
frun('fold :2delete', '2delete'); frun('fold :move fold down', '4move 30'); frun('fold :move up', '28move 1')
frun('fold :move range', '12,14move 2'); frun('fold dd on fold', 'normal! 19Gdd'); frun('fold put', '3put =[\'a\',\'b\',\'c\']')
frun('fold o', 'normal! 10Gonew'); frun('fold J', 'normal! 2GJ'); frun('fold undo', 'undo'); frun('fold :copy', '5,9copy 0')
frun('fold append api', 'call append(8, ["p", "q"])'); frun('fold deleteline', 'call deletebufline("%", 3, 4)')
frun('fold setline grow', 'call setline(line("$") + 1, "tail")'); frun('fold marks', 'marks')

-- Invalid marks after deleting lines; :delmarks.
fresh('short.txt', 10)
vim.cmd('9mark a'); vim.cmd('10mark B'); vim.cmd('8mark c')
vim.cmd('new other.txt'); vim.api.nvim_buf_set_lines(0, 0, -1, false, lines(3, 'other'))
record('shrink other buffer', function()
  local buf = vim.fn.bufnr('short.txt')
  vim.fn.deletebufline(buf, 2, 10)
  return {vim.fn.getbufline(buf, 1, '$'), marks()}
end)
keys("'B invalid", "'B"); vim.cmd('silent! buffer short.txt'); keys("'a after shrink", "'a"); keys('`c after shrink', '`c')
run(':marks shrunk', 'marks')
run(':delmarks a', 'delmarks a'); run(':delmarks B', 'delmarks B'); run(':delmarks a-c', 'delmarks a-c')
run(':delmarks bad range', 'delmarks c-a'); run(':delmarks bad', 'delmarks !x'); run(':delmarks none', 'delmarks')
run(':delmarks!', 'delmarks!'); run(':delmarks! arg', 'delmarks! a'); run(':delmarks specials', 'delmarks \\"[]<>^.'); run(':delmarks A-Z0-9', 'delmarks A-Z0-9')
run(':marks cleared', 'marks')

-- Last cursor position ('") when leaving a buffer and a window.
fresh('last.txt', 30)
vim.fn.cursor(17, 4)
vim.cmd('edit last2.txt'); vim.api.nvim_buf_set_lines(0, 0, -1, false, lines(5, 'l2')); vim.cmd('silent write!')
record('last cursor after edit', function() return {vim.api.nvim_buf_get_mark(vim.fn.bufnr('last.txt'), '"'), vim.fn.getpos([['"]])} end)
vim.cmd('buffer last.txt'); keys([['"]], [['"]]); keys('`"', 'gg`"')
vim.cmd('split'); vim.fn.cursor(22, 2); vim.cmd('close')
record('last cursor after close', function() return {vim.api.nvim_buf_get_mark(0, '"'), vim.fn.getpos([['"]]), vim.fn.getpos('.')} end)
vim.cmd('tabnew last.txt'); vim.fn.cursor(11, 5); vim.cmd('tabclose')
record('last cursor after tabclose', function() return vim.api.nvim_buf_get_mark(0, '"') end)
vim.fn.cursor(3, 1); vim.cmd('enew'); vim.cmd('buffer last.txt')
record('last cursor after enew', function() return {vim.api.nvim_buf_get_mark(0, '"'), vim.fn.getpos('.')} end)
vim.fn.cursor(8, 2); vim.cmd('bunload | buffer last.txt')
record('last cursor after bunload', function() return {vim.api.nvim_buf_get_mark(0, '"'), vim.fn.getpos('.')} end)
run(':marks last', 'marks')

-- ShaDa round trip of global and numbered marks.
fresh('shada.txt', 20)
vim.cmd('3mark A'); vim.cmd('7mark Z'); vim.fn.setpos("'Q", {0, 12, 3, 0}); vim.cmd('5mark a'); vim.fn.cursor(14, 2)
keys('shada jumps', 'ggG10G')
local shada = vim.fn.tempname()
run(':wshada!', 'wshada! ' .. shada)
vim.cmd('delmarks A-Z0-9a-z'); vim.cmd('clearjumps')
run('after clear', 'marks')
run(':rshada!', 'rshada! ' .. shada); run(':marks restored', 'marks AZQa0'); run(':jumps restored', 'jumps')
keys("'A restored", "'A"); keys('`Q restored', '`Q'); keys("'0 restored", "'0")
run(':wshada again', 'wshada! ' .. shada); run(':rshada again', 'rshada ' .. shada); run(':marks numbered', 'marks 0123')
vim.cmd('silent! bwipeout! shada.txt')
run(':marks wiped file', 'marks AZQ'); keys("'A wiped", "'A")
run(':jumps final', 'jumps'); run(':clearjumps final', 'clearjumps'); run(':jumps cleared', 'jumps')

vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
