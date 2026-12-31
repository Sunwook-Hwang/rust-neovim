-- Probe for tests/t2_small_bundle_verify.py: highlight-group name lookups across name lengths
-- (syn_name2id stack buffer) and 'foldexpr'/'foldtext' sandbox decisions (option index constants).
local out = {}
local function rec(name, value)
  out[#out + 1] = name .. '\t' .. vim.inspect(value, { newline = ' ', indent = '' })
end

-- syn_name2id: lengths around the 32-byte short buffer and the 200-byte limit, any case.
for _, n in ipairs({ 1, 2, 30, 31, 32, 33, 64, 199, 200, 201, 250 }) do
  local name = 'G' .. string.rep('x', n - 1)
  local ok, err = pcall(vim.api.nvim_set_hl, 0, name, { fg = '#123456' })
  rec('set.' .. n, ok and 'ok' or err)
  rec('hlID.' .. n, vim.fn.hlID(name))
  rec('hlID.upper.' .. n, vim.fn.hlID(name:upper()))
  rec('hlexists.lower.' .. n, vim.fn.hlexists(name:lower()))
  rec('id_by_name.' .. n, select(2, pcall(vim.api.nvim_get_hl_id_by_name, name)))
end
rec('hlID.empty', vim.fn.hlID(''))
rec('hlID.missing', vim.fn.hlID('NoSuchGroupT2'))
rec('hlID.builtin', vim.fn.hlID('normal') == vim.fn.hlID('Normal'))
rec('hlID.digits', vim.fn.hlID('a1_B2.c3@d4') == vim.fn.hlID('A1_b2.C3@D4'))

-- extmark hl_group / virt_text chunk names go through the same lookup.
local ns = vim.api.nvim_create_namespace('t2_small')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'abcdef', 'ghijkl', 'mnopqr' })
local long = 'L' .. string.rep('y', 40)
vim.api.nvim_set_hl(0, long, { bg = '#654321' })
local id = vim.api.nvim_buf_set_extmark(0, ns, 0, 0, {
  end_col = 3,
  hl_group = 'search',
  virt_text = { { 'v', long:lower() } },
})
local mark = vim.api.nvim_buf_get_extmark_by_id(0, ns, id, { details = true })[3]
rec('extmark.hl_group', mark.hl_group)
rec('extmark.virt_text', mark.virt_text)

-- foldexpr / foldtext: set normally vs. set insecurely -> evaluated in the sandbox.
-- Errors are silenced while folding, so detect the sandbox by whether writefile() wrote anything.
local fe_file, ft_file = vim.fn.tempname(), vim.fn.tempname()
vim.g.t2_fe_file, vim.g.t2_ft_file = fe_file, ft_file
vim.cmd([[
function! T2Fe() abort
  call writefile([], g:t2_fe_file)
  return v:lnum == 1 ? '>1' : '='
endfunction
function! T2Ft() abort
  call writefile([], g:t2_ft_file)
  return 'FOLD ' .. (v:foldend - v:foldstart + 1)
endfunction
]])

local function folds(tag)
  vim.fn.delete(fe_file)
  vim.fn.delete(ft_file)
  vim.cmd('normal! zxzM')
  rec(tag .. '.foldlevel', { vim.fn.foldlevel(1), vim.fn.foldlevel(2), vim.fn.foldlevel(3) })
  rec(tag .. '.foldclosed', vim.fn.foldclosed(2))
  rec(tag .. '.foldtextresult', vim.fn.foldtextresult(1))
  rec(tag .. '.fe', vim.fn.filereadable(fe_file) == 1 and 'free' or 'sandbox')
  rec(tag .. '.ft', vim.fn.filereadable(ft_file) == 1 and 'free' or 'sandbox')
end

vim.wo.foldenable = true
vim.wo.foldmethod = 'expr'
vim.wo.foldexpr = 'T2Fe()'
vim.wo.foldtext = 'T2Ft()'
folds('secure')
-- Set from the sandbox: the options are marked insecure and later evaluated in the sandbox.
vim.cmd('sandbox setlocal foldexpr=T2Fe() foldtext=T2Ft()')
folds('insecure')
vim.cmd('setlocal foldexpr=T2Fe() foldtext=T2Ft()')
folds('reset')

vim.fn.delete(fe_file)
vim.fn.delete(ft_file)
local report = assert(io.open(assert(os.getenv('T2_REPORT')), 'w'))
report:write(table.concat(out, '\n') .. '\n')
report:close()
