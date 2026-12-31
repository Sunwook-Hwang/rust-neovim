local api, fn, rows = vim.api, vim.fn, {}
local root = fn.tempname()
local dirs = { root..'/r1', root..'/r2', root..'/packroot/pack/grp/start/example',
  root..'/packroot/start/flat', root..'/packroot/pack/grp/opt/example', root..'/packroot/opt/flat' }
for i,dir in ipairs(dirs) do
  fn.mkdir(dir..'/plugin','p')
  for _,extension in ipairs({'vim','lua','txt'}) do
    local text = extension=='lua' and ("vim.cmd([[call add(g:seen, '%s')]])"):format(i..extension)
      or ("call add(g:seen, '%s')"):format(i..extension)
    fn.writefile({text},dir..'/plugin/runtime-probe.'..extension)
  end
  fn.writefile({"call add(g:seen, 'space')"},dir..'/plugin/space name.vim')
end
vim.o.packpath=root..'/packroot'
vim.o.runtimepath=dirs[1]..','..dirs[2]
for _,prefix in ipairs({'','S ','START ','O ','OPT ','P ','PACK ','A ','ALL ','st ','STARTING '}) do
  for _,bang in ipairs({'','!'}) do
    for _,pat in ipairs({'plugin/runtime-probe.*','plugin/runtime-probe.lua','plugin/missing.vim'}) do
      vim.g.seen={}
      local ok,err=pcall(vim.cmd,'runtime'..bang..' '..prefix..pat)
      rows[#rows+1]={prefix,bang,pat,ok,tostring(err):match('E%d+') or '',vim.g.seen}
    end
  end
end
for _,cmd in ipairs({'runtime ','runtime A','runtime START plugin/r','runtime ALL ',
  'runtime plugin/r','runtime plugin/space\\ name.vim plugin/r'}) do
  rows[#rows+1]={cmd,fn.getcompletion(cmd,'cmdline')}
end
fn.delete(root,'rf')
fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
