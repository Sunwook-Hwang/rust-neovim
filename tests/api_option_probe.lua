-- Option API function contracts; no attached UI, redraw loop or timing.
local a,rows=vim.api,{}
vim.o.swapfile=false
local b=a.nvim_create_buf(true,false);a.nvim_set_current_buf(b);local root=a.nvim_get_current_win()
local other=a.nvim_create_buf(true,false);local w=a.nvim_open_win(other,false,{split='right',win=root})
local function record(name,fn)local ok,v=pcall(fn);rows[#rows+1]={name,ok,v==nil and vim.NIL or v}end
local function attempt(fn)local ok,v=pcall(fn);return {ok,v==nil and vim.NIL or v}end
local contexts={{},{scope='local'},{scope='global'},{scope='bad'},{scope=''},{win=0},{win=root},{win=w},{win=-1},{win=999999},{buf=0},{buf=b},{buf=other},{buf=-1},{buf=999999},{buf=b,win=root},{buf=b,scope='global'},{win=root,scope='global'},{filetype='contract'},{filetype='contract',scope='local'},{filetype='contract',buf=b},{filetype='contract',win=root}}
for _,name in ipairs({'shiftwidth','sw','number','statusline','undolevels','filetype','encoding','ruler','scrolloff','winborder','pumborder','unknown','한','number\000x',''})do
 for _,opts in ipairs(contexts)do
  record('get '..name..' '..#rows,function()return attempt(function()return a.nvim_get_option_value(name,opts)end)end)
  record('info '..name..' '..#rows,function()return attempt(function()return a.nvim_get_option_info2(name,opts)end)end)
 end
end
for _,name in ipairs({'shiftwidth','number','statusline','undolevels','scrolloff','ruler','filetype','unknown'})do
 for _,value in ipairs({false,true,0,3,-1,2147483648,'', '한',{}, {'x'}, {answer=42},vim.NIL})do
  for _,opts in ipairs({{}, {scope='local'},{scope='global'},{buf=b},{win=root},{win=w}})do
   record('set '..name..' '..#rows,function()
    local old=a.nvim_get_option_value(name=='unknown'and'shiftwidth'or name,{})
    local out=attempt(function()a.nvim_set_option_value(name,value,opts)end)
    local state=attempt(function()return a.nvim_get_option_value(name,opts)end)
    if name~='unknown'then pcall(a.nvim_set_option_value,name,old,{})end
    return {out,state,a.nvim_get_current_win()==root,a.nvim_get_current_buf()==b}
   end)
  end
 end
end
record('all options info',function()return a.nvim_get_all_options_info()end)
local g=a.nvim_create_augroup('api-option-contract',{clear=true})
a.nvim_create_autocmd('FileType',{group=g,pattern='contract',callback=function()vim.bo.shiftwidth=7;vim.bo.expandtab=true end})
for _,name in ipairs({'shiftwidth','expandtab','filetype','number','statusline','unknown'})do
 record('filetype default '..name,function()
  local before={a.nvim_get_current_win(),a.nvim_get_current_buf(),#a.nvim_list_bufs(),#a.nvim_list_wins()}
  local out=attempt(function()return a.nvim_get_option_value(name,{filetype='contract'})end)
  return {out,before,{a.nvim_get_current_win(),a.nvim_get_current_buf(),#a.nvim_list_bufs(),#a.nvim_list_wins()}}
 end)
end
a.nvim_del_augroup_by_id(g)
for _,mode in ipairs({'throw','wipe','open','switch'})do
 record('filetype callback '..mode,function()
  local g=a.nvim_create_augroup('api-option-contract',{clear=true})
  a.nvim_create_autocmd('FileType',{group=g,pattern='contract',once=true,callback=function()
   if mode=='throw'then error('filetype contract failure')
   elseif mode=='wipe'then a.nvim_buf_delete(0,{force=true})
   elseif mode=='open'then vim.cmd('split')
   elseif mode=='switch'then a.nvim_set_current_buf(other)end
  end})
  local out=attempt(function()return a.nvim_get_option_value('shiftwidth',{filetype='contract'})end)
  a.nvim_del_augroup_by_id(g)
  local current={a.nvim_get_current_win()==root,a.nvim_get_current_buf()==b}
  for _,win in ipairs(a.nvim_list_wins())do if win~=root and win~=w then a.nvim_win_close(win,true)end end
  a.nvim_set_current_win(root);a.nvim_set_current_buf(b)
  return {out,current}
 end)
end
local ffi=require('ffi')
ffi.cdef[[typedef struct OObj OObj;typedef struct{char*data;size_t size;} OString;typedef struct{size_t size,capacity;OObj *items;} OArray;struct OObj{int type;union{bool boolean;int64_t integer;double floating;OString string;OArray array;void *dict[3];int luaref;}data;};OArray api_option_fixture_types(void);void api_free_array(OArray);]]
local fixture=ffi.load(vim.env.REOVIM_API_SNAPSHOT)
record('Native Object tags/channel',function()
 local ar=fixture.api_option_fixture_types();local out={}
 for i=0,tonumber(ar.size)-1 do local v=ar.items[i]
  if v.type==0 then out[#out+1]=vim.NIL elseif v.type==2 then out[#out+1]=tonumber(v.data.integer)
  elseif v.type==4 then out[#out+1]=ffi.string(v.data.string.data,v.data.string.size)else error('Native type '..tonumber(v.type))end
 end
 ffi.C.api_free_array(ar);return out
end)
local function bytes(v)
 if type(v)=='string'then v=v:gsub('at 0x%x+','at <address>');return {bytes=(v:gsub('.',function(c)return string.format('%02x',c:byte())end))}
 elseif type(v)=='table'then local r={};for k,x in pairs(v)do r[k]=bytes(x)end;return r end;return v
end
for _,r in ipairs(rows)do r[3]=bytes(r[3])end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
