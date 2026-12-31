
local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.cmd('edit '..vim.fn.fnameescape(root..'/a.c'))
vim.o.tags=root..'/tags';vim.o.tagfunc=''
local function stable(r)if type(r)=='string' then return r:gsub('0x%x+','<address>')end;return r end
local rows={}
local function item(n)return {tagname='tag'..n,from={vim.fn.bufnr(),n,4,3},bufnr=vim.fn.bufnr(),matchnr=n,user_data='user'..n}end
local many={};for i=1,25 do many[i]=item(i)end
vim.cmd('vsplit');local other=vim.fn.win_getid();vim.cmd('wincmd w')
for _,w in ipairs({vim.fn.win_getid(),other})do
 for _,initial in ipairs({0,1,19,20})do
  local base={};for i=1,initial do base[i]=item(i)end
  for _,action in ipairs({'a','r','t'})do
   for _,value in ipairs({{}, {curidx=-5},{curidx=99},{curidx=3}, {items={item(1)}},{items=many},{items={}}, {items=vim.NIL},{items=3},{items={{tagname='bad'}}},{items={{tagname='bad',from={-1,1,1}}}},{items={{tagname='目录',from={vim.fn.bufnr(),2,2147483647,4},user_data='值',matchnr=-2}}},{items={{tagname=99,from={0,2,0},matchnr='0',bufnr='5'}}},{items={1,item(2)},curidx=2}})do
    vim.fn.settagstack(w,{items=base},'r')
    local ok,result=pcall(vim.fn.settagstack,w,value,action)
    rows[#rows+1]={w,initial,action,ok,stable(result),vim.fn.gettagstack(w)}
   end
  end
 end
end
local captured
_G.TagStackGuard=function()
 local ok,result=pcall(vim.fn.settagstack,0,{items={}},'r');captured={ok,stable(result),vim.fn.gettagstack()}
 return {{name='callback',filename=root..'/a.c',cmd='1'}}
end
vim.o.tagfunc='v:lua.TagStackGuard'
for _,pattern in ipairs({'alpha','missing','^a'})do
 local result=vim.fn.taglist(pattern);rows[#rows+1]={pattern,captured,result,vim.fn.gettagstack()}
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
