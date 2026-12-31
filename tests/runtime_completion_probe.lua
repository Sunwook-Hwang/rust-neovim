-- Use private roots so installed plugins cannot change the candidate set.
local root = vim.fn.tempname()
local rtp, pack = root..'/rtp', root..'/packroot'
local observations = {}
local function create(relative)
  local f = root..'/'..relative
  vim.fn.mkdir(vim.fs.dirname(f), 'p')
  vim.fn.writefile({}, f)
end
for _, dir in ipairs({'rtp', 'rtp/after', 'packroot/pack/us/start/p1', 'packroot/pack/us/opt/q1', 'packroot/start/p2', 'packroot/opt/q2'}) do
  for _, sub in ipairs({'', 'compiler/', 'colors/', 'syntax/', 'ftplugin/', 'indent/'}) do
    for _, file in ipairs({'alpha.vim','alpha.lua','alpha.txt','alt/nest.lua','λ/actual.vim'}) do
      create(dir..'/'..sub..file)
    end
  end
end
vim.opt.rtp = {rtp, rtp..'/after'}
vim.opt.pp = {pack}
for _, cmd in ipairs({'runtime ', 'runtime START ', 'runtime OPT ', 'runtime PACK ', 'runtime ALL ', 'compiler ', 'colorscheme ', 'set ft=', 'packadd '}) do
  for _, pat in ipairs({'', 'a', 'alpha', 'alt/', 'alt/n', 'λ/', 'compiler/', 'colors/a', 'S', 'q', 'missing'}) do
    local matches = vim.fn.getcompletion(cmd..pat, 'cmdline')
    observations[#observations+1]={cmd,pat,matches}
  end
end
assert(vim.tbl_contains(vim.fn.getcompletion('packadd q', 'cmdline'), 'q1'))
assert(vim.tbl_contains(vim.fn.getcompletion('compiler a', 'cmdline'), 'alpha'))
vim.fn.delete(root, 'rf')
vim.fn.writefile({vim.json.encode(observations)}, assert(vim.env.REOVIM_REPORT))
