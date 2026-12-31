local fn, api, root, rows = vim.fn, vim.api, vim.fn.tempname(), {}
local ordinary, normal_after, packages, compact = root..'/rtp', root..'/rtp/after', root..'/pp', root..'/pp2'
local function fixture(path, label, relative)
  local stem = relative or 'plugin'
  fn.mkdir(path..'/'..stem, 'p')
  fn.writefile({('call add(g:pack_hits, "%s-vim")'):format(label)}, path..'/'..stem..'/01.vim')
  fn.writefile({('vim.cmd([[call add(g:pack_hits, "%s-lua")]])'):format(label)}, path..'/'..stem..'/02.lua')
end
local start = packages..'/pack/group/start/startprobe'
local optional = packages..'/pack/group/opt/optprobe'
fixture(ordinary,'ordinary')
fixture(normal_after,'after')
fixture(start,'start')
fixture(start..'/after','start-after')
fixture(optional,'opt')
fixture(optional..'/after','opt-after')
fixture(optional,'detect','ftdetect')
fixture(compact..'/start/short','short')
vim.o.runtimepath=ordinary..','..normal_after
vim.o.packpath=packages..','..compact
vim.g.pack_hits={}
local function record(label)
  local paths={}
  for _, p in ipairs(api.nvim_list_runtime_paths()) do
    paths[#paths+1]=(p:gsub(vim.pesc(root),'<tree>'))
  end
  rows[#rows+1]={label,vim.g.pack_hits,paths}
end
record('initial')
vim.cmd('packadd! optprobe')
assert(#vim.g.pack_hits==0)
record('add only')
vim.g.did_load_filetypes=0
vim.cmd('packadd optprobe')
assert(vim.deep_equal(vim.g.pack_hits,{'opt-vim','opt-lua'}))
record('opt without detectors')
vim.g.did_load_filetypes=1
vim.cmd('packadd optprobe')
assert(vim.deep_equal(vim.list_slice(vim.g.pack_hits,3),{'opt-vim','opt-lua','detect-vim','detect-lua'}))
record('opt with detectors')
vim.g.pack_hits={}
vim.cmd('packloadall')
assert(vim.deep_equal(vim.g.pack_hits,{'start-vim','start-lua','short-vim','short-lua'}))
record('first start load')
vim.cmd('packloadall')
record('second load')
vim.cmd('packloadall!')
record('forced reload')
-- Exercise startup in a new editor, including loading packages from a user's plugin.
for _, from_plugin in ipairs({false,true}) do
  local init, output=root..'/init.vim',root..'/startup.json'
  local command=from_plugin and 'packloadall' or '" automatically load packages at startup'
  fn.writefile({command},ordinary..'/plugin/00.vim')
  fn.writefile({'set nocompatible', 'let g:pack_hits=[]',
                'let &runtimepath='..fn.string(ordinary..','..normal_after),
                'let &packpath='..fn.string(packages..','..compact)}, init)
  local save='call writefile([json_encode(g:pack_hits)], '..fn.string(output)..')'
  local proc=vim.system({vim.v.progpath,'--headless','-u',init,'-i','NONE','--startuptime',root..'/timing',
                         '-c',save,'-c','qa!'}, {text=true}):wait(10000)
  assert(proc.code==0, proc.stderr)
  local hits=vim.json.decode(fn.readfile(output)[1])
  assert(vim.list_contains(hits,'ordinary-vim') and vim.list_contains(hits,'start-vim'))
  rows[#rows+1]={'startup',from_plugin,hits}
end
fn.delete(root,'rf')
fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
