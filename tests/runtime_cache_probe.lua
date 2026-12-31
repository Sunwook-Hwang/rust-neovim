local api, fn, uv, rows = vim.api,vim.fn,vim.uv,{}
local base=fn.tempname()
local a,b,c=base..'/a',base..'/b',base..'/c'
for idx,dir in ipairs({a,b,c}) do
  fn.mkdir(dir..'/lua','p')
  fn.mkdir(dir..'/plugin','p')
  fn.writefile({'return '..idx},dir..'/lua/cacheprobe.lua')
  fn.writefile({'call add(g:hits, '..idx..')'},dir..'/plugin/swap.vim')
end
local function relative(list)
  local out={}
  for _,path in ipairs(list) do out[#out+1] = path:gsub(vim.pesc(base),'<tree>') end
  return out
end
local function inspect(label)
  local found=relative(api.nvim_get_runtime_file('lua/cacheprobe.lua',true))
  local paths={}
  for _,item in ipairs(api.nvim__runtime_inspect()) do
    if item.path:find(base,1,true) then
      paths[#paths+1]={item.path:gsub(vim.pesc(base),'<tree>'),item.pos_in_rtp,item.after==true,item.has_lua==true}
    end
  end
  rows[#rows+1]={label,found,paths}
end
vim.o.packpath=''
for _,dirs in ipairs({{a},{a,b},{b,c},{},{c,a,b}}) do
  vim.o.runtimepath=table.concat(dirs,',')
  inspect('set')
  inspect('cached')
end
vim.g.cacheprobe_next_path=c
fn.writefile({"call add(g:hits,1)", "let &runtimepath = g:cacheprobe_next_path",
  "let g:nested_count = len(nvim_get_runtime_file('lua/cacheprobe.lua',v:true))"},a..'/plugin/swap.vim')
vim.o.runtimepath=a..','..b
vim.g.hits={}
vim.cmd('runtime! plugin/swap.vim')
assert(vim.deep_equal(vim.g.hits,{1,2}) and vim.g.nested_count==1)
rows[#rows+1]={'nested',vim.g.hits,vim.g.nested_count}
inspect('after nested')
for index,dir in ipairs({c,b,a}) do
  vim.o.runtimepath=dir
  inspect('thread refresh')
  local output=base..'/thread-output'
  local worker=uv.new_thread(function(file)
    local stream=assert(io.open(file,'w'))
    local ok,value=pcall(require,'cacheprobe')
    stream:write(ok and tostring(value) or 'missing')
    stream:close()
  end,output)
  worker:join()
  local result=fn.readfile(output)
  assert(vim.deep_equal(result,{tostring(4-index)}))
  rows[#rows+1]={'thread',result}
end
fn.delete(base,'rf')
fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
