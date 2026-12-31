-- Actual buffer API contracts; no UI attachment, timing or redraw loop.
local a, rows = vim.api, {}
vim.o.swapfile=false
local function record(name,fn)
 local ok,v=pcall(fn);rows[#rows+1]={name,ok,v==nil and vim.NIL or v}
end
local function call(name,...)
 local args={...};record(name..' '..#rows,function()
 local ok,v=pcall(a[name],unpack(args));return {ok,v==nil and vim.NIL or v}
 end)
end
local b=a.nvim_create_buf(true,false)
a.nvim_set_current_buf(b)
local ns=a.nvim_create_namespace('buffer-contract')
local seeds={{''},{'ASCII','한🙂','é','a\000b','tail'},{'a','bb','ccc','dddd'}}
for _,seed in ipairs(seeds) do
 a.nvim_buf_set_lines(b,0,-1,true,seed)
 for _,range in ipairs({{0,-1},{-1,-1},{-2,-1},{0,0},{1,3},{-20,20},{20,30},{3,1}}) do
  for _,strict in ipairs({false,true}) do call('nvim_buf_get_lines',b,range[1],range[2],strict) end
 end
 for i=-2,#seed+1 do call('nvim_buf_get_offset',b,i) end
 call('nvim_buf_line_count',b);call('nvim_buf_get_changedtick',b)
 for _,span in ipairs({{0,0,0,0},{0,0,0,-1},{0,-1,0,-1},{0,1,0,2},{0,-20,0,20},{0,0,#seed-1,-1},{-1,0,-1,-1},{1,0,0,0},{#seed,0,#seed,0}}) do
  call('nvim_buf_get_text',b,span[1],span[2],span[3],span[4],{})
 end
end
local function state()
 return {a.nvim_buf_get_lines(b,0,-1,true),a.nvim_win_get_cursor(0),a.nvim_buf_get_mark(b,'a'),a.nvim_buf_get_extmarks(b,ns,0,-1,{details=true})}
end
for _,range in ipairs({{0,0},{0,1},{1,3},{0,-1},{-1,-1},{-2,-1},{-20,20},{3,1}}) do
 for _,replacement in ipairs({{}, {''},{'X'},{'한🙂','a\000b','Z'},{'bad\nline'}}) do
  record('set lines '..#rows,function()
   a.nvim_buf_set_lines(b,0,-1,true,{'alpha','한🙂','gamma','delta'})
   a.nvim_win_set_cursor(0,{2,0});a.nvim_buf_set_mark(b,'a',3,1,{})
   a.nvim_buf_clear_namespace(b,ns,0,-1);a.nvim_buf_set_extmark(b,ns,1,0,{id=1,end_row=2,end_col=2})
   local ok,err=pcall(a.nvim_buf_set_lines,b,range[1],range[2],false,replacement)
   return {ok,ok and vim.NIL or err,state()}
  end)
 end
end
for _,span in ipairs({{0,0,0,0},{0,1,0,3},{0,-1,0,-1},{0,2,2,3},{1,0,1,3},{0,0,3,-1},{-1,0,-1,-1},{1,2,0,0},{0,-20,0,20},{4,0,4,0}}) do
 for _,replacement in ipairs({{}, {''},{'X'},{'한🙂','a\000b','Z'},{'bad\nline'}}) do
  record('set text '..#rows,function()
   a.nvim_buf_set_lines(b,0,-1,true,{'alpha','한🙂','gamma','delta'})
   a.nvim_win_set_cursor(0,{2,0});a.nvim_buf_set_mark(b,'a',3,1,{})
   a.nvim_buf_clear_namespace(b,ns,0,-1);a.nvim_buf_set_extmark(b,ns,1,0,{id=1,end_row=2,end_col=2})
   local ok,err=pcall(a.nvim_buf_set_text,b,span[1],span[2],span[3],span[4],replacement)
   return {ok,ok and vim.NIL or err,state()}
  end)
 end
end
for _,id in ipairs({-1,0,999999}) do
 for _,name in ipairs({'nvim_buf_line_count','nvim_buf_get_changedtick','nvim_buf_get_name','nvim_buf_is_valid','nvim_buf_is_loaded'}) do call(name,id) end
 call('nvim_buf_get_lines',id,0,-1,true);call('nvim_buf_get_text',id,0,0,0,0,{})
 call('nvim_buf_set_lines',id,0,0,true,{});call('nvim_buf_set_text',id,0,0,0,0,{})
end
for _,v in ipairs({1,false,'한',{x={1,true}}}) do call('nvim_buf_set_var',b,'contract',v);call('nvim_buf_get_var',b,'contract') end
call('nvim_buf_del_var',b,'contract');call('nvim_buf_get_var',b,'contract');call('nvim_buf_del_var',b,'missing')
for _,mode in ipairs({'n','i','bad'}) do
 call('nvim_buf_set_keymap',b,mode,'Q','j',{silent=true});
 record('get keymap '..mode,function()local ok,t=pcall(a.nvim_buf_get_keymap,b,mode);if not ok then return {false,t} end;local r={};for _,m in ipairs(t) do if m.lhs=='Q' then r[#r+1]={m.lhs,m.rhs,m.silent,m.buffer} end end;return {true,r} end)
 call('nvim_buf_del_keymap',b,mode,'Q')
end
call('nvim_buf_del_keymap',b,'n','missing')
a.nvim_buf_set_lines(b,0,-1,true,{'alpha','beta'})
for _,mark in ipairs({'a','A','!','','ab'}) do call('nvim_buf_set_mark',b,mark,1,2,{});call('nvim_buf_get_mark',b,mark);call('nvim_buf_del_mark',b,mark) end
call('nvim_buf_set_mark',b,'a',999,0,{})
call('nvim_buf_call',b,function()return {a.nvim_get_current_buf(),{answer=42}} end)
call('nvim_buf_call',b,function()error('buffer contract')end)
record('name/autocommand restore',function()
 local other=a.nvim_create_buf(true,false);local events={}
 local group=a.nvim_create_augroup('buffer_contract',{clear=true})
 a.nvim_create_autocmd({'BufFilePre','BufFilePost'},{group=group,callback=function(ev)events[#events+1]={ev.event,ev.buf};a.nvim_set_current_buf(other)end})
 a.nvim_set_current_buf(b);local ok,err=pcall(a.nvim_buf_set_name,b,vim.env.REOVIM_FIXTURE..'/named')
 a.nvim_del_augroup_by_id(group)
 return {ok,ok and vim.NIL or err,a.nvim_get_current_buf(),a.nvim_buf_get_name(b),events}
end)
a.nvim_set_current_buf(b)
record('unmodifiable',function()
 a.nvim_set_option_value('modifiable',false,{buf=b})
 local x={pcall(a.nvim_buf_set_lines,b,0,1,true,{'x'})};local y={pcall(a.nvim_buf_set_text,b,0,0,0,1,{'x'})}
 a.nvim_set_option_value('modifiable',true,{buf=b});return {x,y,a.nvim_buf_get_lines(b,0,-1,true)}
end)
record('undo/redo',function()
 a.nvim_buf_set_lines(b,0,-1,true,{'before','second'});vim.cmd('let &ul = &ul')
 a.nvim_buf_set_text(b,0,1,1,3,{'X','Y'});local after=a.nvim_buf_get_lines(b,0,-1,true)
 vim.cmd('undo');local before=a.nvim_buf_get_lines(b,0,-1,true);vim.cmd('redo')
 return {after,before,a.nvim_buf_get_lines(b,0,-1,true)}
end)
record('callbacks/edit/reentrant',function()
 local t=a.nvim_create_buf(true,false);local log={};local once=false
 local function capture(...)log[#log+1]={...}end
 assert(a.nvim_buf_attach(t,false,{utf_sizes=true,on_lines=function(...)
  capture(...);if not once then once=true;a.nvim_buf_attach(t,false,{on_lines=function(...)capture('second',...);return true end})end
 end,on_bytes=capture,on_changedtick=capture,on_detach=capture,on_reload=capture}))
 a.nvim_buf_set_lines(t,0,-1,true,{'한🙂','a\000b'});a.nvim_buf_set_text(t,0,1,1,1,{'x','z'})
 a.nvim_buf_delete(t,{force=true});return log
end)
record('unloaded/ensure loaded',function()
 local t=a.nvim_create_buf(true,false);a.nvim_buf_delete(t,{unload=true,force=true})
 local r={a.nvim_buf_is_valid(t),a.nvim_buf_is_loaded(t),a.nvim_buf_line_count(t),a.nvim_buf_get_lines(t,0,-1,true),a.nvim_buf_attach(t,false,{on_lines=function()end})}
 a.nvim_buf_set_lines(t,0,-1,true,{'loaded'});r[#r+1]=a.nvim_buf_get_lines(t,0,-1,true);a.nvim_buf_delete(t,{force=true});return r
end)
record('delete/call restoration',function()
 local current=a.nvim_get_current_buf();local t=a.nvim_create_buf(true,false)
 local ok,value=pcall(a.nvim_buf_call,t,function()a.nvim_buf_delete(t,{force=true});return 42 end)
 return {ok,value,a.nvim_get_current_buf()==current,a.nvim_buf_is_valid(t)}
end)
record('all windows cursor adjustment',function()
 a.nvim_set_current_buf(b);a.nvim_buf_set_lines(b,0,-1,true,{'alpha','second','third','fourth'})
 local first=a.nvim_get_current_win();vim.cmd('vsplit');local second=a.nvim_get_current_win()
 a.nvim_win_set_cursor(first,{1,3});a.nvim_win_set_cursor(second,{4,2})
 a.nvim_buf_set_lines(b,1,3,true,{'new'})
 local r={a.nvim_win_get_cursor(first),a.nvim_win_get_cursor(second)}
 a.nvim_buf_set_text(b,0,2,2,1,{'X','Y'})
 r[#r+1]=a.nvim_win_get_cursor(first);r[#r+1]=a.nvim_win_get_cursor(second)
 a.nvim_win_close(second,true);return r
end)
record('visual selection adjustment',function()
 a.nvim_set_current_buf(b);a.nvim_buf_set_lines(b,0,-1,true,{'alpha','second','third'})
 a.nvim_win_set_cursor(0,{2,3});vim.cmd('normal! vj')
 a.nvim_buf_set_text(b,0,2,2,1,{'X'})
 local r={a.nvim_get_mode(),a.nvim_win_get_cursor(0),vim.fn.getpos('v')}
 vim.cmd('normal! '..string.char(27));return r
end)
-- Deterministic varied spans exercise byte columns and repeated mutation state.
for i=0,119 do record('varied edits '..i,function()
 a.nvim_set_current_buf(b);a.nvim_buf_set_lines(b,0,-1,true,{'alpha','한🙂','a\000b','delta'})
 a.nvim_buf_clear_namespace(b,ns,0,-1);a.nvim_buf_set_extmark(b,ns,i%4,0,{id=1,right_gravity=i%2==0})
 a.nvim_buf_set_mark(b,'a',i%4+1,0,{});a.nvim_win_set_cursor(0,{i%4+1,i%3})
 local sr=i%4;local er=math.min(3,sr+math.floor(i/4)%4)
 local sc=math.floor(i/16)%7-1;local ec=math.floor(i/7)%9-1
 local repl=({{}, {''}, {'X'}, {'a\000b','🙂'}, {'long','replacement','tail'}})[i%5+1]
 local ok,e=pcall(a.nvim_buf_set_text,b,sr,sc,er,ec,repl)
 return {ok,ok and vim.NIL or e,state()}
end)end
local ffi=require('ffi')
ffi.cdef[[typedef struct BObj BObj;typedef struct{char *data;size_t size;} BString;typedef struct{size_t size,capacity;BObj *items;} BArray;struct BObj{int type;union{bool boolean;int64_t integer;double floating;BString string;BArray array;void *dict[3];int luaref;}data;};
BArray api_buffer_fixture_lines(int,int64_t,int64_t,bool);BArray api_buffer_fixture_legacy(int,int64_t,int,const char*,size_t);BArray api_buffer_fixture_remote(int);void api_free_array(BArray);]]
local fixture=ffi.load(vim.env.REOVIM_API_SNAPSHOT)
local function array_values(ar)
 local r={};for i=0,tonumber(ar.size)-1 do local v=ar.items[i];local kind=tonumber(v.type)
 if kind==0 then r[#r+1]=vim.NIL elseif kind==1 then r[#r+1]=v.data.boolean elseif kind==2 then r[#r+1]=tonumber(v.data.integer) elseif kind==4 then r[#r+1]=v.data.string.size==0 and '' or ffi.string(v.data.string.data,v.data.string.size) elseif kind==5 then r[#r+1]=array_values(v.data.array) else error('unexpected fixture type '..kind) end end;return r
end
local function result(ar)local r=array_values(ar);ffi.C.api_free_array(ar);return r end
for _,index in ipairs({-6,-3,-2,-1,0,1,2,3,999}) do
 for action=0,2 do record('legacy '..index..' '..action,function()
  a.nvim_buf_set_lines(b,0,-1,true,{'first','a\000b','last'})
  return {result(fixture.api_buffer_fixture_legacy(b,index,action,'X\000Y',3)),a.nvim_buf_get_lines(b,0,-1,true)}
 end)end
end
a.nvim_buf_set_lines(b,0,-1,true,{'a\000b','한🙂','tail'})
for _,vim_channel in ipairs({false,true}) do for _,range in ipairs({{0,-1},{1,3},{-20,20},{3,1}})do record('arena get lines '..#rows,function()return result(fixture.api_buffer_fixture_lines(b,range[1],range[2],vim_channel))end)end end
record('remote attach/detach',function()return result(fixture.api_buffer_fixture_remote(b))end)
record('statistics',function()local s=a.nvim__buf_stats(b);return s end)
local function bytes(value)
 if type(value)=='string' then
  if value:find('stack traceback:',1,true)then value=value:gsub('at 0x%x+','at <address>')
  end
  local start=value:find(vim.env.REOVIM_FIXTURE,1,true)
  while start do value=value:sub(1,start-1)..'<fixture>'..value:sub(start+#vim.env.REOVIM_FIXTURE);start=value:find(vim.env.REOVIM_FIXTURE,1,true)end
  return {bytes=(value:gsub('.',function(c)return string.format('%02x',c:byte())end))}
 elseif type(value)=='table'then local out={};for k,v in pairs(value)do out[k]=bytes(v)end;return out
 end;return value
end
for _,row in ipairs(rows)do row[3]=bytes(row[3])end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
