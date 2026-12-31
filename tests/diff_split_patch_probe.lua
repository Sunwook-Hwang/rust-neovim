local api, fn = vim.api, vim.fn
local cwd, dir = fn.getcwd(), fn.tempname()
fn.mkdir(dir, 'p')
vim.cmd.cd(fn.fnameescape(dir))
local rows = {}
local function record(label)
  local win = api.nvim_get_current_win()
  local views = {}
  for _, id in ipairs(api.nvim_tabpage_list_wins(0)) do
    local state = api.nvim_win_call(id, function()
      return {fn.expand('%:t'), fn.getline(1, '$'), fn.line('.'), vim.wo.diff, vim.wo.foldmethod}
    end)
    views[#views+1] = {id == win, state}
  end
  rows[#rows+1] = {label, views, fn.getcwd() == dir, #api.nvim_list_tabpages()}
end
fn.writefile({'one','two','three'}, 'original')
fn.writefile({'zero','one','two changed','three'}, 'other')
for _, layout in ipairs({'vertical', 'horizontal'}) do
  vim.o.diffopt = 'internal,filler,' .. layout
  vim.cmd.edit('original')
  vim.cmd('normal! 2G')
  vim.cmd('tab diffsplit other')
  record(layout)
  vim.cmd('diffoff!')
  vim.cmd('close')
end
vim.cmd.edit('original')
if fn.has('unix') == 1 and fn.executable('patch') == 1 then
  fn.writefile({'--- original','+++ other','@@ -1,3 +1,3 @@',' one','-two','+patched',' three'}, 'a patch')
  vim.cmd('diffpatch ' .. fn.fnameescape('a patch'))
  record('external patch')
  vim.cmd('diffoff!')
  vim.cmd('bwipeout!')
end
vim.cmd([[
function! DiffProbePatch()
  call writefile(readfile(v:fname_in) + ['from expression'], v:fname_out)
endfunction
]])
vim.o.patchexpr = 'DiffProbePatch()'
vim.cmd('diffpatch ' .. fn.fnameescape('a patch'))
record('expression')
vim.cmd('diffoff!')
vim.cmd('bwipeout!')
vim.o.patchexpr = '0'
local ok, err = pcall(vim.cmd, 'diffpatch missing')
rows[#rows+1] = {'empty output', ok, tostring(err):match('E%d+') or ''}
vim.cmd.cd(fn.fnameescape(cwd))
fn.delete(dir, 'rf')
fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
