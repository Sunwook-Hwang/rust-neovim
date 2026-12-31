-- Effective shiftwidth/softtabstop, indent queries, smartindent gates and :retab overflow.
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
end
local function keys(label, k)
  record(label, function()
    vim.v.errmsg = ''
    local ok, e = pcall(vim.cmd, 'silent! normal ' .. vim.api.nvim_replace_termcodes(k, true, true, true))
    local err = vim.v.errmsg; vim.v.errmsg = ''
    return {ok, e, err, vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getpos('.')}
  end)
end
local function run(label, cmd)
  record(label, function()
    local out = vim.fn.execute(cmd, 'silent!')
    local err = vim.v.errmsg; vim.v.errmsg = ''
    return {out, err, vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getpos('.')}
  end)
end
local text = {'plain', '\tone tab', '    four', '\t  mixed here', '  \t x', '', '#define X', '{', 'if (x) {', '(defun f (a)', '        deep        text'}
local settings = {
  {sw = 0, ts = 8, sts = 0, vts = '', et = false},
  {sw = 4, ts = 8, sts = -1, vts = '', et = false},
  {sw = 0, ts = 3, sts = -1, vts = '', et = true},
  {sw = 0, ts = 8, sts = -1, vts = '2,5,9', et = false},
  {sw = 3, ts = 8, sts = 2, vts = '4,8', et = true},
  {sw = 0, ts = 8, sts = 6, vts = '7,3', et = false},
}
for si, s in ipairs(settings) do
  local tag = ('s%d '):format(si)
  local function setup()
    buf(text)
    vim.bo.shiftwidth = s.sw; vim.bo.tabstop = s.ts; vim.bo.softtabstop = s.sts; vim.bo.vartabstop = s.vts; vim.bo.expandtab = s.et
  end
  setup()
  record(tag .. 'shiftwidth()', function()
    local out = {vim.fn.shiftwidth()}
    for c = 0, 24 do out[#out + 1] = vim.fn.shiftwidth(c) end
    return out
  end)
  record(tag .. 'indent()', function()
    local out = {}
    for l = 0, #text + 1 do out[#out + 1] = vim.fn.indent(l) end
    vim.fn.cursor(4, 1)
    out[#out + 1] = vim.fn.indent('.')
    return out
  end)
  record(tag .. 'indent other buffer', function()
    local b = vim.api.nvim_get_current_buf()
    vim.cmd('new'); vim.bo.tabstop = 5
    local out = {}
    vim.api.nvim_buf_call(b, function() for l = 1, #text do out[#out + 1] = vim.fn.indent(l) end end)
    out[#out + 1] = vim.fn.indent(1)
    vim.cmd('bwipeout!')
    return out
  end)
  for _, k in ipairs({'>>', '2G>>', '3G<<', '4G3>>', '5G<<', 'Vjj>', 'gg>G', 'gg<G', '4G>>..', '11G<<', '11G>>'}) do
    setup(); keys(tag .. k, k)
  end
  for _, round in ipairs({false, true}) do
    setup(); vim.o.shiftround = round
    keys(tag .. 'sr=' .. tostring(round) .. ' shifts', '3G>>4G<<5G>>11G<<')
    run(tag .. 'sr=' .. tostring(round) .. ' :>', '2,5>>')
    run(tag .. 'sr=' .. tostring(round) .. ' :<', '2,5<')
  end
  vim.o.shiftround = false
  for _, k in ipairs({'A<Tab>x<Esc>', 'I<Tab><Tab>y<Esc>', '3GI<BS>z<Esc>', '4GA<Tab><BS><BS>w<Esc>', '2GI<C-t>a<Esc>', '4GI<C-d>b<Esc>',
                      '5GA<C-t><C-t>c<Esc>', '3GA 0<C-d>d<Esc>', '11GA<Tab><Tab><BS>e<Esc>', '6Gi<Tab>x<Tab><BS><BS><BS>f<Esc>', '2Gcc<Tab>g<Esc>'}) do
    setup(); keys(tag .. k, k)
  end
  for _, sta in ipairs({true, false}) do
    setup(); vim.o.smarttab = sta
    keys(tag .. 'sta=' .. tostring(sta), 'ggI<Tab>a<Esc>3GI<BS>b<Esc>GA<Tab><BS>c<Esc>')
  end
  vim.o.smarttab = true
  setup(); run(tag .. ':retab', 'retab'); setup(); run(tag .. ':retab!', 'retab! 4'); setup(); run(tag .. ':retab vts', 'retab 3,6')
end

-- smartindent / cindent gates (may_do_si, preprocs_left).
for _, o in ipairs({
  {si = true, cin = false, inde = '', paste = false},
  {si = true, cin = true, inde = '', paste = false},
  {si = false, cin = true, inde = '', paste = false},
  {si = true, cin = false, inde = 'indent(v:lnum - 1)', paste = false},
  {si = true, cin = false, inde = '', paste = true},
  {si = false, cin = false, inde = '', paste = false},
  {si = false, cin = true, inde = '', paste = false, cinkeys = '0{,0},:,!^F,o,O,e', cino = ''},
  {si = false, cin = true, inde = '', paste = false, cino = '#1'},
}) do
  local tag = ('si=%s cin=%s inde=%q paste=%s cink=%s cino=%s '):format(o.si, o.cin, o.inde, o.paste, o.cinkeys, o.cino)
  local function setup()
    buf({'int f()', '{', '    if (x) {', '        y;', '    }', '    #define A', '  # two', '}'})
    vim.o.paste = false
    vim.bo.shiftwidth = 4; vim.bo.autoindent = true
    vim.bo.smartindent = o.si; vim.bo.cindent = o.cin; vim.bo.indentexpr = o.inde
    if o.cinkeys then vim.bo.cinkeys = o.cinkeys end
    if o.cino then vim.bo.cinoptions = o.cino end
    vim.o.paste = o.paste
  end
  for _, k in ipairs({'3Gonew<Esc>', '3GOabove<Esc>', '4Go}<Esc>', '4Go#if<Esc>', '4Go{<Esc>', '6G>>', '7G>>', '6G<<', '7G<<', '6GV>', 'gg=G',
                      '4GA<CR>#x<Esc>', '2Gox<Esc>', '5Go<Esc>', '4G>>', '3GA<CR>else<Esc>'}) do
    setup(); keys(tag .. k, k)
  end
  setup(); run(tag .. ':>', '6,7>'); setup(); run(tag .. ':<', '6,7<')
end
vim.o.paste = false

-- lisp with 'indentexpr' and 'lispoptions' (use_indentexpr_for_lisp).
for _, o in ipairs({{lisp = true, inde = '', lop = ''}, {lisp = true, inde = '7', lop = ''}, {lisp = true, inde = '7', lop = 'expr:1'},
                    {lisp = true, inde = '7', lop = 'expr:0'}, {lisp = false, inde = '7', lop = 'expr:1'}, {lisp = true, inde = '', lop = 'expr:1'}}) do
  local tag = ('lisp=%s inde=%q lop=%q '):format(o.lisp, o.inde, o.lop)
  local function setup()
    buf({'(defun f (a b)', '(let ((x 1)', '(y 2))', '(+ x y)))', ''})
    vim.bo.autoindent = true; vim.bo.shiftwidth = 2
    vim.bo.lisp = o.lisp; vim.bo.indentexpr = o.inde; vim.bo.lispoptions = o.lop
  end
  for _, k in ipairs({'gg=G', '2G==', '3G==', '2Gonew<Esc>', '1GA<CR>(x<Esc>', '3Gcc(z)<Esc>', 'G=='}) do setup(); keys(tag .. k, k) end
  setup(); record(tag .. 'lispindent()', function() return {vim.fn.lispindent(2), vim.fn.lispindent(3), vim.fn.lispindent(4)} end)
end

-- :retab producing an over-long line (emsg_text_too_long), inside and outside try.
local function long()
  buf({string.rep('\t', 40) .. 'x', 'short\tline', string.rep(' \t', 30)})
  vim.bo.tabstop = 8; vim.bo.expandtab = true
end
long(); run('retab huge', 'retab 9999')
long(); run('retab huge!', 'retab! 9999')
long(); record('retab huge in try', function()
  local ok, e = pcall(vim.cmd, 'try | retab 9999 | catch | let g:caught = v:exception | endtry')
  return {ok, e, vim.g.caught, vim.fn.strlen(vim.fn.getline(1)), vim.fn.getline(2)}
end)
long(); vim.bo.expandtab = false; run('retab huge noet', 'retab! 9999'); run('retab back', 'retab! 8')
long(); run('retab bad arg', 'retab 0'); run('retab negative', 'retab -1'); run('retab list', 'retab 4,8,x')

vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
