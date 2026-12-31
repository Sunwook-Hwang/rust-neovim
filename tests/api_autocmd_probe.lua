-- API autocmd function/state contracts;no attached UI,timing or typing/redraw loop.
local a,rows=vim.api,{}
vim.o.swapfile=false
local b=a.nvim_create_buf(true,false);a.nvim_set_current_buf(b)
local group=a.nvim_create_augroup('api-autocmd-contract',{clear=true})
local function attempt(fn)local ok,v=pcall(fn);return {ok,v==nil and vim.NIL or v}end
local function record(name,fn)local ok,v=pcall(fn);rows[#rows+1]={name,ok,v==nil and vim.NIL or v}end
local function reset()a.nvim_create_augroup('api-autocmd-contract',{clear=true});vim.g.autocmd_calls={}end
local events={vim.NIL,'','User','BufEnter',{'User','BufEnter'},{},{'User','Unknown'},{'Unknown','User'},{'User',2},{'User\n'},'User\000suffix',true,42}
local options={{command='let g:autocmd_value=1'},{callback=function(ev)local calls=vim.g.autocmd_calls;calls[#calls+1]={ev.id,ev.event,ev.group,ev.match,ev.buf,ev.file,ev.data};vim.g.autocmd_calls=calls end},
 {},{command='',callback=function()end},{callback='AutocmdContract'},{callback=42},{command=42},
 {command='',once=true},{command='',nested=true},{command='',desc='description'},
 {command='',pattern='a,b'},{command='',pattern={'a,b','c'}},{command='',pattern={}},{command='',pattern=42},{command='',pattern={'x',42}},{command='',pattern={'x\ny'}},{command='',pattern='a\000b'},
 {command='',buf=b},{command='',buffer=b},{command='',buf=b,buffer=b},{command='',buf=b,pattern='x'},
 {command='',buf=-1},{command='',buf=999999},{command='',group='missing'},{command='',group=0},{command='',group=2147483648},{command='',group=true},
}
vim.cmd('function! AutocmdContract(ev)\nlet g:autocmd_value=9\nendfunction')
for _,ev in ipairs(events)do for _,opts in ipairs(options)do
 record('create '..#rows,function()
  reset();local o=vim.deepcopy(opts);if o.group==nil then o.group=group end
  local out=attempt(function()return a.nvim_create_autocmd(ev,o)end)
  return {out,a.nvim_get_autocmds({group=group})}
 end)
end end
local function populate()
 reset()
 a.nvim_create_autocmd({'User','BufEnter'},{group=group,pattern={'a,b','c'},command='let g:autocmd_value=3',desc='cmd'})
 a.nvim_create_autocmd('User',{group=group,buf=b,once=true,callback=function(ev)vim.g.autocmd_value=ev.buf end,desc='local'})
 a.nvim_create_autocmd('User',{group=group,pattern='call',callback='AutocmdContract',desc='vimfunction'})
end
local filters={{},{event='User'},{event={'User','BufEnter'}},{event={}},{event=true},{event={'User',42}},{event='Unknown'},
 {event='User\000suffix'},{pattern='a'},{pattern='a,b'},{pattern={'a','c'}},{pattern={}},{pattern=42},{pattern={'a',42}},
 {pattern=string.rep('x',1000)},{pattern=(function()local t={}for i=1,257 do t[i]='x'end return t end)()},
 {buf=b},{buffer=b},{buf=0},{buf={b,0}},{buf={}},{buf={b,-1}},{buf={b,true}},{buf=true},{buf=999999},
 {buf=b,buffer=b},{buf=b,pattern='a'},{group='api-autocmd-contract'},{group='missing'},{group=0},{group=2147483648},{group=true},
 {id=-1},{id=0},{id=2147483648},{id=2^40},{pattern='<buffer>'},{pattern='<buffer=0>'},{pattern='<buffer='..b..'>'},
}
for _,filter in ipairs(filters)do record('query '..#rows,function()populate();local o=vim.deepcopy(filter);if o.group==nil then o.group=group end;return attempt(function()return a.nvim_get_autocmds(o)end)end)end
for _,filter in ipairs(filters)do record('clear '..#rows,function()populate();local o=vim.deepcopy(filter);if o.group==nil then o.group=group end;local out=attempt(function()a.nvim_clear_autocmds(o)end);return {out,a.nvim_get_autocmds({group=group})}end)end
for _,id in ipairs({0,-1,999999,2147483648})do record('delete '..id,function()return attempt(function()a.nvim_del_autocmd(id)end)end)end
record('delete actual command',function()reset();local id=a.nvim_create_autocmd('User',{group=group,command=''});return {attempt(function()a.nvim_del_autocmd(id)end),a.nvim_get_autocmds({group=group}),attempt(function()a.nvim_del_autocmd(id)end)}end)
for _,name in ipairs({'','extra-group','extra-group\000suffix'})do for _,clear in ipairs({vim.NIL,false,true,42})do
 record('group create '..#rows,function()
  local o={};if clear~=vim.NIL then o.clear=clear end
  local out=attempt(function()return a.nvim_create_augroup(name,o)end)
  local removed=attempt(function()return a.nvim_del_augroup_by_name(name)end)
  return {out,removed}
 end)
end end
for _,id in ipairs({0,-1,999999,2147483648})do record('group delete id '..id,function()return attempt(function()a.nvim_del_augroup_by_id(id)end)end)end
record('group reuse/clear/delete',function()
 local id=a.nvim_create_augroup('extra-group',{clear=true});a.nvim_create_autocmd('User',{group=id,command=''})
 local same=a.nvim_create_augroup('extra-group',{clear=false});local keep=a.nvim_get_autocmds({group=id})
 a.nvim_create_augroup('extra-group',{});local clear=a.nvim_get_autocmds({group=id});a.nvim_del_augroup_by_id(id)
 return {id,same,keep,clear,attempt(function()return a.nvim_get_autocmds({group=id})end)}
end)
local execopts={{},{pattern='a,b'},{pattern={'a','b','c'}},{pattern={}},{pattern=42},{pattern={'x',true}},
 {buf=b},{buffer=b},{buf=b,buffer=b},{buf=b,pattern='a'},{buf=-1},{buf=999999},
 {group='missing'},{group=0},{group=2147483648},{group=true},{modeline=false},{data={key='value'}},{data=false}}
for _,ev in ipairs(events)do for _,opts in ipairs(execopts)do record('execute '..#rows,function()
 reset();a.nvim_create_autocmd({'User','BufEnter'},{group=group,pattern='*',callback=function(event)
  local calls=vim.g.autocmd_calls;calls[#calls+1]={event.event,event.group,event.match,event.buf,event.file,event.data};vim.g.autocmd_calls=calls
 end})
 local o=vim.deepcopy(opts);if o.group==nil then o.group=group end
 local out=attempt(function()a.nvim_exec_autocmds(ev,o)end);return {out,vim.g.autocmd_calls,a.nvim_get_current_buf()}
end)end end
record('callback once/remove/throw',function()
 reset();local id=a.nvim_create_autocmd('User',{group=group,once=true,callback=function()error('expected callback failure')end})
 local out=attempt(function()a.nvim_exec_autocmds('User',{group=group,modeline=false})end)
 return {id,out,a.nvim_get_autocmds({group=group}),attempt(function()a.nvim_exec_autocmds('User',{group=group,modeline=false})end)}
end)
record('callback returns delete',function()
 reset();a.nvim_create_autocmd('User',{group=group,callback=function()return true end});a.nvim_exec_autocmds('User',{group=group,modeline=false});return a.nvim_get_autocmds({group=group})
end)
local ffi=require('ffi')
ffi.cdef[[typedef struct AObj AObj;typedef struct{char*data;size_t size;} AString;typedef struct{size_t size,capacity;AObj *items;} AArray;struct AObj{int type;union{bool boolean;int64_t integer;double floating;AString string;AArray array;void *dict[3];int luaref;}data;};AArray api_autocmd_fixture_types(void);void api_free_array(AArray);]]
local fixture=ffi.load(vim.env.REOVIM_API_SNAPSHOT)
record('Native Object tags/references',function()
 local ar=fixture.api_autocmd_fixture_types();local out={}
 for i=0,tonumber(ar.size)-1 do local v=ar.items[i]
  if v.type==2 then out[#out+1]=tonumber(v.data.integer)
  elseif v.type==4 then out[#out+1]=ffi.string(v.data.string.data,v.data.string.size)
  elseif v.type==0 then out[#out+1]=vim.NIL else error('Native type '..tonumber(v.type))end
 end
 ffi.C.api_free_array(ar);return out
end)
local function bytes(v)
 if type(v)=='function'then return {lua_function=true}
 elseif type(v)=='string'then v=v:gsub('at 0x%x+','at <address>'):gsub('function: 0x%x+','function: <address>');return {bytes=(v:gsub('.',function(c)return string.format('%02x',c:byte())end))}
 elseif type(v)=='table'then local r={};for k,x in pairs(v)do r[k]=bytes(x)end;return r end;return v
end
for _,r in ipairs(rows)do r[3]=bytes(r[3])end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
