local fn, api, root, rows = vim.fn, vim.api, vim.fn.tempname(), {}
local pp=root..'/pack-base'
local a,b,c=root..'/one',root..'/two',root..'/after'
for _,dir in ipairs({a,b,c,root..'/notafter',root..'/after/tail',pp,pp..'/pack/g/opt/noafter',
  pp..'/pack/g/opt/alpha/after',pp..'/pack/g/opt/beta/after',pp..'/pack/g/opt/gamma/after'}) do
  fn.mkdir(dir,'p')
end
vim.o.packpath=pp
local function norm(v) return (v:gsub(vim.pesc(root),'<tree>')) end
local function state(label)
  local list={}
  api.nvim_get_runtime_file('does-not-exist',true)
  for _,d in ipairs(api.nvim__runtime_inspect()) do
    list[#list+1]={norm(d.path),d.after or false,d.pack_inserted or false,norm(vim.o.runtimepath:sub(1,d.pos_in_rtp))}
  end
  rows[#rows+1]={label,norm(vim.o.runtimepath),list}
end
for i,entries in ipairs({{pp,a,c},{a,c},{a,b},{c,a},{pp}, {}, {root..'/notafter',root..'/after/tail',b},
                         {root..'/after-here',a,b},{a,pp,a,c}}) do
  for _,cached in ipairs({false,true}) do
    vim.o.runtimepath=table.concat(entries,',')
    if cached then api.nvim_get_runtime_file('does-not-exist',true) end
    for _,name in ipairs({'alpha','noafter','beta','alpha'}) do
      vim.cmd('packadd! '..name)
      state(('case %d %s %s'):format(i,cached,name))
    end
  end
end
fn.mkdir(a..'/nested','p')
fn.writefile({'packadd! gamma','let g:inside_paths = nvim_list_runtime_paths()'},a..'/nested/add.vim')
vim.o.runtimepath=table.concat({a,pp,c},',')
vim.cmd('runtime nested/add.vim')
state('nested cache reference')
local found=false
for _,p in ipairs(vim.g.inside_paths) do if p:find('/opt/gamma$') then found=true end end
assert(found)
fn.delete(root,'rf')
fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
