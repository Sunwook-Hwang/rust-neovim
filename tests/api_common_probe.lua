-- Actual API helper/converter/dispatch contracts, without redraw or timing.
vim.o.swapfile = false
local ffi = require('ffi')
ffi.cdef[[
typedef struct {char *data;size_t size;} ApiTestString;
typedef struct ApiTestObject ApiTestObject;
typedef struct {size_t size,capacity;ApiTestObject *items;} ApiTestArray;
typedef struct ApiTestPair ApiTestPair;
typedef struct {size_t size,capacity;ApiTestPair *items;} ApiTestDict;
struct ApiTestObject {int type;union {bool boolean;int64_t integer;double floating;ApiTestString string;ApiTestArray array;ApiTestDict dict;int luaref;} data;};
struct ApiTestPair {ApiTestString key;ApiTestObject value;};
typedef struct {int type;char *msg;} ApiTestError;
typedef struct {char *str;size_t ptr_off;int type,opt_index;bool is_hlgroup;} ApiTestKey;
typedef struct {uint64_t flags;int64_t integer;double floating;bool boolean;ApiTestString string;ApiTestDict dict;ApiTestObject object;int handle;} ApiTestKeyset;
typedef struct {const char *name;void *fn;bool fast,arena;} ApiTestHandler;
ApiTestString cbuf_to_string(const char *,size_t);
ApiTestString cstrn_to_string(const char *,size_t);
ApiTestString cstrn_as_string(char *,size_t);
char *string_to_cstr(ApiTestString);
ApiTestArray string_to_array(ApiTestString,bool,void *);
ApiTestObject copy_object(ApiTestObject,void *);
void api_free_object(ApiTestObject);
void api_free_string(ApiTestString);
void api_free_array(ApiTestArray);
void api_free_dict(ApiTestDict);
void api_clear_error(ApiTestError *);
void api_set_error(ApiTestError *,int,const char *,...);
bool api_object_to_bool(ApiTestObject,const char *,bool,ApiTestError *);
char *api_typename(int);
void *find_buffer_by_handle(int,ApiTestError *);
void *find_window_by_handle(int,ApiTestError *);
void *find_tab_by_handle(int,ApiTestError *);
int64_t normalize_index(void *,int64_t,bool,bool *);
ApiTestString buf_get_text(void *,int64_t,int64_t,int64_t,ApiTestError *);
bool api_dict_to_keydict(void *,ApiTestKey *(*)(const char *,size_t),ApiTestDict,ApiTestError *);
ApiTestDict api_keydict_to_dict(void *,ApiTestKey *,size_t,void *);
ApiTestHandler msgpack_rpc_get_handler_for(const char *,size_t,ApiTestError *);
typedef struct {ApiTestString text;int hl_id;} ApiTestChunk;
typedef struct {size_t size,capacity;ApiTestChunk *items;} ApiTestMessage;
typedef struct {void *exception,*private_messages,*messages;int interrupted;bool throwing;int rethrow,emsg;} ApiTestTry;
void try_enter(ApiTestTry *);void try_leave(const ApiTestTry *,ApiTestError *);
extern bool got_int;extern int trylevel;
ApiTestMessage parse_hl_msg(ApiTestArray,bool,ApiTestError *);
void hl_msg_free(ApiTestMessage);
bool set_mark(void *,ApiTestString,int64_t,int64_t,ApiTestError *);
const char *get_default_stl_hl(void *,bool,int);
void xfree(void *);
]]
local C, rows = ffi.C, {}
local function record(name,fn)
  local ok,value = pcall(fn)
  rows[#rows+1] = {name,ok,value}
end
local function str(s) return ffi.new('ApiTestString',{ffi.cast('char *',s),#s}) end
local function bytes(s) return s.size==0 and '' or ffi.string(s.data,s.size) end
local function error() local e=ffi.new('ApiTestError[1]');e[0].type=-1;return e end
local function message(e) local s=e[0].type==-1 and '' or ffi.string(e[0].msg);local k=e[0].type;C.api_clear_error(e);return {k,s} end
local function object(kind,value)
  local o=ffi.new('ApiTestObject');o.type=kind
  if kind==1 then o.data.boolean=value elseif kind==2 or kind>=8 then o.data.integer=value elseif kind==3 then o.data.floating=value elseif kind==4 then o.data.string=str(value) end
  return o
end
for _,s in ipairs({'','abc','a\000b','한🙂é','\r\n\000\n',string.rep('x',4097)}) do
 record('strings '..#s,function()
  local out={}
  local owned=C.cbuf_to_string(s,#s);out[1]=bytes(owned);C.api_free_string(owned)
  for _,n in ipairs({0,1,#s,#s+1}) do
   local bounded=C.cstrn_to_string(s,n);out[#out+1]=bytes(bounded);C.api_free_string(bounded)
  end
  local p=C.string_to_cstr(str(s));out[#out+1]=ffi.string(p,#s);assert(p[#s]==0);C.xfree(p)
  return out
 end)
 for _,crlf in ipairs({false,true}) do
  record('lines '..#s..' '..tostring(crlf),function()
   local a=C.string_to_array(str(s),crlf,nil);local out={}
   for i=0,tonumber(a.size)-1 do out[#out+1]=bytes(a.items[i].data.string) end
   C.api_free_array(a);return out
  end)
 end
end
for _,s in ipairs({'a\nb\n','a\rb\r','a\r\nb\n','\n','\r\n','a\000b\r\nc'}) do
 for _,crlf in ipairs({false,true}) do record('split '..s..tostring(crlf),function()
  local a=C.string_to_array(str(s),crlf,nil);local out={};for i=0,tonumber(a.size)-1 do out[#out+1]=bytes(a.items[i].data.string) end;C.api_free_array(a);return out
 end) end
end
for kind=0,10 do
 if kind~=5 and kind~=6 and kind~=7 then
  for _,default in ipairs({false,true}) do record('bool '..kind..tostring(default),function()
   local e=error();local o=object(kind,kind==1 and true or kind==4 and 'x' or 5)
   local b=C.api_object_to_bool(o,'test',default,e);return {b,message(e),ffi.string(C.api_typename(kind))}
  end) end
 end
end
for _,n in ipairs({0,1,32,1048575,1048576,1048593}) do record('formatted error '..n,function()
 local e=error();local s=string.rep('a',n);C.api_set_error(e,1,'%s:%d',ffi.cast('const char *',s),ffi.new('int',17));local out={e[0].type,#ffi.string(e[0].msg),ffi.string(e[0].msg):sub(-10)};C.api_clear_error(e);C.api_clear_error(e);assert(e[0].type==-1 and e[0].msg==nil);return out
end) end
vim.api.nvim_buf_set_lines(0,0,-1,true,{'abcdef','한🙂',''})
for _,handle in ipairs({0,vim.api.nvim_get_current_buf(),-1,2147483647}) do record('buffer handle '..handle,function()
 local e=error();local b=C.find_buffer_by_handle(handle,e);return {b~=nil,message(e)}
end) end
for _,kind in ipairs({'window','tab'}) do for _,handle in ipairs({0,-1,2147483647}) do record(kind..' handle '..handle,function()
 local e=error();local b=(kind=='window' and C.find_window_by_handle or C.find_tab_by_handle)(handle,e);return {b~=nil,message(e)}
end) end end
local e=error();local b=C.find_buffer_by_handle(0,e);assert(e[0].type==-1)
for _,index in ipairs({-100,-4,-3,-2,-1,0,1,2,3,4,100}) do for _,exclusive in ipairs({false,true}) do record('index '..index..tostring(exclusive),function()
 local flag=ffi.new('bool[1]');local n=C.normalize_index(b,index,exclusive,flag);return {tonumber(n),flag[0]}
end) end end
for _,start in ipairs({-100,-7,-1,0,3,6,100}) do for _,stop in ipairs({-100,-1,0,3,6,100}) do record('text '..start..':'..stop,function()
 local err=error();local s=C.buf_get_text(b,1,start,stop,err);return {bytes(s),message(err)}
end) end end
record('try saved state and interrupt',function()
 local saved=ffi.new('ApiTestTry[1]');local level=C.trylevel;local initial=C.got_int;local err=error()
 C.try_enter(saved);assert(C.trylevel==level+1);C.got_int=true;C.try_leave(saved,err);assert(C.trylevel==level and C.got_int==initial)
 return message(err)
end)
for _,name in ipairs({'a','A','', 'aa','!'}) do for _,line in ipairs({0,1,3,4,-1}) do record('mark '..name..' '..line,function()
 local err=error();local ok=C.set_mark(b,str(name),line,0,err);return {ok,message(err)}
end) end end
record('default status highlight',function()
 local err=error();local w=C.find_window_by_handle(0,err);return {ffi.string(C.get_default_stl_hl(w,false,0)),ffi.string(C.get_default_stl_hl(w,true,0))}
end)
for _,valid in ipairs({false,true}) do for _,iserr in ipairs({false,true}) do record('highlight message '..tostring(valid)..tostring(iserr),function()
 local children=ffi.new('ApiTestObject[2]');children[0]=object(4,'a\000b');children[1]=object(valid and 4 or 1,valid and 'Normal' or true)
 local outer=ffi.new('ApiTestObject[1]');outer[0].type=5;outer[0].data.array=ffi.new('ApiTestArray',{2,2,children})
 local err=error();local m=C.parse_hl_msg(ffi.new('ApiTestArray',{1,1,outer}),iserr,err);local result={tonumber(m.size),message(err)}
 for i=0,tonumber(m.size)-1 do result[#result+1]={bytes(m.items[i].text),m.items[i].hl_id} end;C.hl_msg_free(m);return result
end) end end
record('deep Object copy preserves borrowed originals',function()
 local children=ffi.new('ApiTestObject[3]');children[0]=object(4,'a\000b');children[1]=object(2,123);children[2]=object(1,true)
 local pair=ffi.new('ApiTestPair[1]');pair[0].key=str('key');pair[0].value.type=5;pair[0].value.data.array=ffi.new('ApiTestArray',{3,3,children})
 local obj=ffi.new('ApiTestObject');obj.type=6;obj.data.dict=ffi.new('ApiTestDict',{1,1,pair})
 local copy=C.copy_object(obj,nil);local a=copy.data.dict.items[0].value.data.array;local result={bytes(copy.data.dict.items[0].key),bytes(a.items[0].data.string),tonumber(a.items[1].data.integer),a.items[2].data.boolean}
 assert(copy.data.dict.items~=pair and a.items~=children and a.items[0].data.string.data~=children[0].data.string.data);C.api_free_object(copy);assert(bytes(children[0].data.string)=='a\000b');return result
end)
-- Full generated method table plus invalid bounded/non-ASCII names.
local api=vim.fn.api_info()
for _,method in ipairs(api.functions) do record('dispatch '..method.name,function()
 local err=error();local h=C.msgpack_rpc_get_handler_for(method.name,#method.name,err);local lua_only={nvim_buf_call=true,nvim_win_call=true,nvim_set_decoration_provider=true};assert((h.fn~=nil)==not lua_only[method.name]);return {h.name~=nil and ffi.string(h.name) or '',h.fast,h.arena,message(err)}
end) end
for _,name in ipairs({'','x','nvim_get_modeX','nvim_get_mode\000tail','한',string.rep('x',29)}) do record('invalid dispatch '..name,function()
 local err=error();local h=C.msgpack_rpc_get_handler_for(name,#name,err);return {h.fn~=nil,message(err)}
end) end
-- Optional bits are set before validation, and conversion borrows the keyset input.
local specs={{'integer',2},{'floating',3},{'boolean',1},{'string',4},{'dict',6},{'object',0},{'handle',8}}
local keys=ffi.new('ApiTestKey[8]');local names={}
for i,spec in ipairs(specs) do
 names[i]=spec[1];keys[i-1].str=ffi.cast('char *',names[i]);keys[i-1].ptr_off=ffi.offsetof('ApiTestKeyset',names[i]);keys[i-1].type=spec[2];keys[i-1].opt_index=i-1
end
local hash=ffi.cast('ApiTestKey *(*)(const char *,size_t)',function(p,n)
 local name=ffi.string(p,n);for i,spec in ipairs(specs) do if name==spec[1] then return keys+i-1 end end;return nil
end)
for _,spec in ipairs(specs) do for kind=0,10 do if kind~=7 then record('key '..spec[1]..' '..kind,function()
 local value=object(kind,kind==1 and true or kind==4 and 'text' or 19)
 local pair=ffi.new('ApiTestPair[1]');pair[0].key=str(spec[1]);pair[0].value=value
 local dict=ffi.new('ApiTestDict',{1,1,pair});local target=ffi.new('ApiTestKeyset[1]');local err=error()
 local ok=C.api_dict_to_keydict(target,hash,dict,err);local result={ok,tonumber(target[0].flags),message(err)}
 if ok then local converted=C.api_keydict_to_dict(target,keys,7,nil);result[#result+1]=tonumber(converted.size);-- Borrowed nested payloads must not be deep-freed.
 C.xfree(converted.items) end
 return result
end) end end end
hash:free()
-- Iterative Vim typval walker: aliases, cycles, binary Blob, functions/partials.
for _,expr in ipairs({'v:null','v:true','v:false','0','-9223372036854775807','1.25',"'한🙂'",'0z','0z0061FF','[]','{}','[1,[2],{"a":3}]','function("len")','function("printf", ["%s"])'}) do record('convert '..expr,function() return vim.api.nvim_eval(expr) end) end
record('cycle and aliases',function()
 vim.cmd('let g:api_cycle=[] | call add(g:api_cycle,g:api_cycle) | let g:api_alias=[1,2] | let g:api_shared=[g:api_alias,g:api_alias]')
 local cycle=vim.api.nvim_get_var('api_cycle');local alias=vim.api.nvim_get_var('api_shared');return {cycle,alias,vim.api.nvim_get_var('api_cycle')}
end)
for _,value in ipairs({false,42,1.5,'a\000b',{}, {1,2,{'x'}}, {a=1,b='한'}}) do record('var roundtrip '..vim.inspect(value),function()
 vim.api.nvim_set_var('api_contract_value',value);local result=vim.api.nvim_get_var('api_contract_value');vim.api.nvim_del_var('api_contract_value');return result
end) end
record('Lua reference copy and invocation',function()
 local fn=function(x) return x+7 end
 vim.api.nvim_set_var('api_luaref',fn)
 local copied=vim.api.nvim_get_var('api_luaref');local value=copied(3)
 vim.api.nvim_del_var('api_luaref');return {value,fn(5),copied(8)}
end)
record('deep list graph and copy IDs',function()
 vim.cmd('let g:api_deep=1 | for i in range(200) | let g:api_deep=[g:api_deep] | endfor')
 local root=vim.api.nvim_get_var('api_deep');local n=0;while type(root)=='table' do root=root[1];n=n+1 end
 local second=vim.api.nvim_get_var('api_deep');vim.api.nvim_del_var('api_deep');return {n,root,type(second)}
end)
record('dict flags and restoration',function()
 vim.cmd('let g:api_locked=1 | lockvar g:api_locked')
 local ok,err=pcall(vim.api.nvim_set_var,'api_locked',2)
 vim.cmd('unlockvar g:api_locked | unlet g:api_locked')
 local failures={ok,tostring(err)}
 for _,command in ipairs({'throw "api exception"','echoerr "api error"','let g:api_after=3'}) do local yes,result=pcall(vim.api.nvim_exec2,command,{output=true});failures[#failures+1]={yes,result} end
 failures[#failures+1]=vim.api.nvim_get_var('api_after');return failures
end)
-- Lua represents integral/finite API floats with Boolean-key tagged tables.
local function serializable(value)
 if type(value)=='string' then return {bytes_hex=(value:gsub('.',function(c) return string.format('%02x',c:byte()) end))} end
 if type(value)~='table' then return value end
 if value[true]~=nil then return {api_tag=value[true],api_payload=serializable(value[false])} end
 local out={};for k,v in pairs(value) do out[k]=serializable(v) end;return out
end
rows=serializable(rows)
local fd=assert(io.open(os.getenv('REOVIM_REPORT'),'wb'));fd:write(vim.json.encode(rows));fd:close();vim.cmd('qa!')
