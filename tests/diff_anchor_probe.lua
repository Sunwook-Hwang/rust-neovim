-- Observe which window and buffer each address uses, and the option state after errors.
local api, rows = vim.api, {}
vim.o.diffopt = 'internal,filler,anchor'
api.nvim_buf_set_lines(0, 0, -1, false, {'red','same','left','same','base','last'})
local a = api.nvim_get_current_win()
vim.cmd.diffthis()
vim.cmd.vnew()
api.nvim_buf_set_lines(0, 0, -1, false, {'blue','same','right','same','base','last','more'})
local b = api.nvim_get_current_win()
vim.cmd.diffthis()
api.nvim_win_set_cursor(a, {2,0})
api.nvim_win_set_cursor(b, {4,0})
vim.fn.setreg('/', 'saved-search')
local function action(label, fn)
  vim.v.errmsg = ''
  local ok, msg = pcall(fn)
  local current = api.nvim_get_current_win()
  rows[#rows+1] = {label, ok, tostring(msg):match('E%d+') or '', vim.v.errmsg:match('E%d+') or '',
    current == a and 'left' or 'right', vim.bo.diffanchors, vim.go.diffanchors,
    api.nvim_win_get_cursor(current), vim.fn.getreg('/')}
end
for _, value in ipairs({'', '.', '$', '$+1', '$+2', '0', '1,3,4', '4,1,4', ',1', '1,,2',
    '1,', 'x', "'a", '1/base/', '1/absent/', string.rep('1,',19)..'1', string.rep('1,',20)..'1'}) do
  action('set '..value, function() vim.o.diffanchors = value end)
  action('update '..value, vim.cmd.diffupdate)
end
vim.o.diffanchors = '1'
api.nvim_set_current_win(a)
vim.cmd('2mark a')
vim.bo.diffanchors = "'a"
action('window local mark', vim.cmd.diffupdate)
api.nvim_set_current_win(b)
vim.bo.diffanchors = '1,3'
action('independent local anchors', vim.cmd.diffupdate)
vim.cmd.hide()
action('hidden window', vim.cmd.diffupdate)
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
