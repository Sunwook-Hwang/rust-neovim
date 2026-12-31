-- Actual Lua/API/Vimscript conversion parents; no timings or editor UI.
local rows={}
local channel=vim.fn.jobstart({vim.v.progpath,'--embed','--headless','-n','-u','NONE','-i','NONE','--noplugin'},{rpc=true})
assert(channel>0,'Cannot start isolated API conversion parent')
local function exec_lua(source,args)
 return vim.rpcrequest(channel,'nvim_exec_lua',source,args)
end
local function canonical(v,seen)
  if v==vim.NIL then return {'NIL'} end
  local t=type(v)
  if t=='number' then return {t,tostring(v)} end
  if t=='string' or t=='boolean' then return {t,v} end
  if t=='function' then return {'function'} end
  if t~='table' then return {t} end
  seen=seen or {}; if seen[v] then return {'cycle'} end; seen[v]=true
  local entries={}
  for k,x in pairs(v) do entries[#entries+1]={canonical(k,seen),canonical(x,seen)} end
  table.sort(entries,function(a,b)return vim.json.encode(a[1])<vim.json.encode(b[1])end)
  seen[v]=nil
  return {vim.islist(v) and 'list' or 'dict',entries}
end
local function check(label,fn)
  local ok,v=pcall(fn)
  if not ok then v=tostring(v):gsub('^.-:%d+: ','') end
  rows[#rows+1]={label,ok,canonical(v)}
end
local function roundtrip(label,v,skip_rpc)
  if not skip_rpc then check(label..':api',function()return exec_lua('return '..vim.inspect(v),{})end) end
  check(label..':var',function()vim.api.nvim_set_var('structure_converter',v);local r=vim.api.nvim_get_var('structure_converter');vim.api.nvim_del_var('structure_converter');return r end)
  check(label..':value',function()return vim.fn.luaeval('_A',v)end)
end
for _,n in ipairs({0,1,2,7,8,16,64,256}) do
  for _,seed in ipairs({'a','한글🙂','a\0b','"\\\n'}) do
    local a,d={},{}
    for i=1,n do a[i]=seed..i;d['k'..i]=i%2==0 and a[i] or {a[i],false,vim.NIL} end
    roundtrip('array:'..n..':'..seed,a)
    roundtrip('dict:'..n..':'..seed,d)
  end
end
for _,v in ipairs({vim.NIL,true,false,0,-1,1.25,2^53,2^63,-2^63,1/0,-1/0,0/0,vim.empty_dict(),{['nul\0key']=17},{[1]='a',[3]='c'},{a=1,[1]=2},{[false]='x'},{[vim.type_idx]=vim.types.float,[vim.val_idx]=1.5},{[vim.type_idx]=vim.types.array,[1]=7,[3]=9},{[vim.type_idx]=vim.types.dictionary,a=17}}) do
 roundtrip('special:'..#rows,v)
end
for _,depth in ipairs({1,2,7,8,9,32,64}) do
 local a='leaf한글🙂'
 for i=1,depth do a=i%2==0 and {k=a} or {a} end
 roundtrip('depth:'..depth,a,depth>9)
 local bad=function()return 'bad' end
 for i=1,depth do bad=i%2==0 and {bad=bad} or {bad} end
 local source='function()return 1 end'
 for i=1,depth do source=i%2==0 and ('{bad='..source..'}') or ('{'..source..'}') end
 check('ref-rejected:'..depth,function()return exec_lua('return '..source,{})end)
 check('after-error:'..depth,function()return exec_lua('return {true,{ok=17}}',{})end)
end
for i=1,16 do
 check('ref-allowed:'..i,function()
  local captured
  vim.api.nvim_create_user_command('StructureConverter',function(opts)captured={opts.args,opts.bang,i};return captured end,{nargs='*',bang=true,desc='한글🙂'})
  vim.cmd('StructureConverter! one two')
  vim.api.nvim_del_user_command('StructureConverter')
  return captured
 end)
 check('keydict-invalid:'..i,function()vim.api.nvim_create_user_command('StructureInvalid',function()end,{nargs={i}})end)
 check('keydict-recover:'..i,function()vim.api.nvim_create_user_command('StructureRecover','echo "x"',{});vim.api.nvim_del_user_command('StructureRecover');return true end)
end
check('cyclic-value',function()
 local a={};a[1]=a
 local r=vim.fn.luaeval('_A',a)
 assert(r[1]==r,'value cycle identity lost')
 return r
end)
vim.fn.jobstop(channel)
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
