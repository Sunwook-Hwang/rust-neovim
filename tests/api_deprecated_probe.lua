local a=vim.api;local rows={}
local function record(name,f)local ok,result=pcall(f);rows[#rows+1]={name,ok,result==nil and vim.NIL or result}end
local function call(name,...)local args={...};record(name..'/'..#rows,function()local ok,r=pcall(a[name],unpack(args));return {ok,r==nil and vim.NIL or r}end)end
for _,source in ipairs({'','echo "hello"','echon "한"','echo 1 | echo 2','throw "fixture"','bogus','echo "before"\nthrow "fixture"','let s:x=3\necho s:x','echo nvim_exec("echo 7",v:true)','echo 1\000echo 2'})do
 for _,output in ipairs({false,true})do call('nvim_exec',source,output);call('nvim_exec','echo "restore"',true)end;call('nvim_command_output',source)
end
for _,name in ipairs({'','missing','tabstop','number','background','scrolloff','shiftwidth','filetype','winhighlight','statusline','modified'})do
 call('nvim_get_option_info',name);call('nvim_get_option',name)
 for _,id in ipairs({0,-1,999999})do call('nvim_buf_get_option',id,name);call('nvim_win_get_option',id,name)end
 for _,value in ipairs({true,false,0,4,'dark','',{},vim.NIL})do
 call('nvim_set_option',name,value);call('nvim_buf_set_option',0,name,value);call('nvim_win_set_option',0,name,value)
 call('nvim_get_option',name);call('nvim_buf_get_option',0,name);call('nvim_win_get_option',0,name)
 end
end
for _,id in ipairs({0,-1,999999})do call('nvim_buf_get_number',id)end
a.nvim_set_hl(0,'FixtureLegacy',{fg=0x123456,bg=0xabcdef,bold=true})
for _,name in ipairs({'FixtureLegacy','Normal','missing','', 'FixtureLegacy\000tail'})do for _,rgb in ipairs({true,false})do call('nvim_get_hl_by_name',name,rgb)end end
for _,id in ipairs({0,-1,1,999999,4294967297})do for _,rgb in ipairs({true,false})do call('nvim_get_hl_by_id',id,rgb)end end
local b=a.nvim_create_buf(false,true);a.nvim_buf_set_lines(b,0,-1,true,{'one','한글','three'})
local ns=a.nvim_create_namespace('fixture-legacy')
for _,line in ipairs({-1,0,1,3,2147483647})do for _,col in ipairs({-1,0,1,2147483647})do for _,finish in ipairs({-1,0,2,2147483647})do
 call('nvim_buf_add_highlight',b,ns,'FixtureLegacy',line,col,finish)
end end end
for _,id in ipairs({0,ns,-1,4294967297})do call('nvim_buf_add_highlight',b,id,'',0,0,-1);call('nvim_buf_add_highlight',b,id,'FixtureLegacy',0,0,-1)end
for _,chunks in ipairs({{},{{'text'}},{{'한','FixtureLegacy'}},{{'a'},{'b','Normal'}},{{42}},{{'a',true}},{42}})do for _,line in ipairs({-1,0,1,3})do call('nvim_buf_set_virtual_text',b,ns,line,chunks,{});record('marks/'..#rows,function()return a.nvim_buf_get_extmarks(b,ns,0,-1,{details=true})end)end end
for _,start in ipairs({-1,0,1,3})do for _,finish in ipairs({-1,0,2,4})do call('nvim_buf_clear_highlight',b,ns,start,finish)end end
for _,msg in ipairs({'','one\n','a\000b\n','partial',' tail\n','1\n2\n',string.rep('a',4200)..'\n'})do
 record('out/'..#rows,function()return a.nvim_exec2('lua vim.api.nvim_out_write('..string.format('%q',msg):gsub('\\\n','\\n')..')',{output=true})end)
 record('err/'..#rows,function()return a.nvim_exec2('silent! lua vim.api.nvim_err_write('..string.format('%q',msg):gsub('\\\n','\\n')..');vim.api.nvim_err_writeln("end")',{output=true})end)
end
local old=vim.notify;vim.notify=function(msg,level,opts)return {msg,level,opts,a.nvim_eval('1+2')}end
for _,msg in ipairs({'','한','a\000b'})do for _,level in ipairs({-1,0,4,999})do call('nvim_notify',msg,level,{title='fixture'})end end
vim.notify=old
local ffi=require('ffi');ffi.cdef[[typedef struct DObj DObj;typedef struct{char*data;size_t size;} DString;typedef struct{size_t size,capacity;DObj*items;} DArray;typedef struct DPair DPair;typedef struct{size_t size,capacity;DPair*items;} DDict;struct DObj{int type;union{bool boolean;int64_t integer;double floating;DString string;DArray array;DDict dict;int luaref;}data;};struct DPair{DString key;DObj value;};DArray api_deprecated_fixture(int,int,int64_t,int64_t,bool,bool,DString,DObj,DArray);void api_free_array(DArray);]]
local lib=ffi.load(vim.env.REOVIM_API_SNAPSHOT);local keep={}
local function str(s)local p=ffi.new('char[?]',#s+1,s);keep[#keep+1]=p;return ffi.new('DString',{p,#s})end
local object
object=function(v)local o=ffi.new('DObj');if type(v)=='number'then o.type=2;o.data.integer=v elseif type(v)=='string'then o.type=4;o.data.string=str(v)elseif type(v)=='boolean'then o.type=1;o.data.boolean=v elseif type(v)=='table'then local p=ffi.new('DObj[?]',math.max(1,#v));keep[#keep+1]=p;for i,x in ipairs(v)do p[i-1]=object(x)end;o.type=5;o.data.array=ffi.new('DArray',{#v,#v,p})end;return o end
local function decode(o)local t=tonumber(o.type);if t==0 then return vim.NIL elseif t==1 then return o.data.boolean elseif t==2 then return tonumber(o.data.integer)elseif t==4 then return ffi.string(o.data.string.data,o.data.string.size)elseif t==5 then local x={};for i=0,tonumber(o.data.array.size)-1 do x[#x+1]=decode(o.data.array.items[i])end;return x elseif t==6 then local x={};for i=0,tonumber(o.data.dict.size)-1 do local p=o.data.dict.items[i];x[ffi.string(p.key.data,p.key.size)]=decode(p.value)end;return x else return {'type',t}end end
local function native(action,handle,first,last,incfirst,inclast,name,value,args)
 record('native/'..action..'/'..#rows,function()keep={};local arr=object(args or {}).data.array;local result=lib.api_deprecated_fixture(action,handle or 0,first or 0,last or -1,incfirst or false,inclast or false,str(name or ''),object(value),arr);local wrap=ffi.new('DObj');wrap.type=5;wrap.data.array=result;local out=decode(wrap);ffi.C.api_free_array(result);return out end)
end
for _,first in ipairs({-5,-2,-1,0,1,3,6})do for _,last in ipairs({-5,-1,0,2,6})do for _,incfirst in ipairs({false,true})do for _,inclast in ipairs({false,true})do native(1,b,first,last,incfirst,inclast)end end end end
for _,action in ipairs({0,2})do for _,first in ipairs({-5,-1,0,1,5})do a.nvim_buf_set_lines(b,0,-1,true,{'one','two','three'});native(action,b,first,first,false,true,'',nil,{'insert','한'});call('nvim_buf_get_lines',b,0,-1,true)end end
for action=3,10,2 do for _,handle in ipairs({0,-1,999999})do for _,name in ipairs({'fixture_legacy','','a\000b'})do native(action,handle,0,0,false,false,name,{1,'nested'});native(action,handle,0,0,false,false,name,42);native(action+1,handle,0,0,false,false,name);native(action+1,handle,0,0,false,false,name)end end end
for _,calls in ipairs({{},{{'nvim_eval',{'1+2'}}},{{'nvim_eval',{'[1,2]'}},{'nvim_eval',{'"later"'}}},{{'nvim_eval',{'1'}},{'nvim_eval',{'missing'}},{'nvim_eval',{'2'}}},{42},{{'nvim_eval'}},{{42,{}}},{{'nvim_eval',42}},{{'unknown',{}}},{{'nvim_get_current_buf',{}}}})do native(11,0,0,0,false,false,'',nil,calls)end
for _,code in ipairs({'return ...','return {1,"한"}','error("fixture")','return vim.api.nvim_exec("echo 3",true)'})do native(12,0,0,0,false,false,code,nil,{1,'x'})end
native(13,0,0,0,false,false,'a\000b')
local function clean(v)if type(v)=='string'then if v:find('stack traceback:',1,true)then v=v:gsub('at 0x%x+','at <address>')end;return {bytes=(v:gsub('.',function(c)return string.format('%02x',c:byte())end))}end;if type(v)~='table'then return v end;local out={};for k,x in pairs(v)do out[k]=clean(x)end;return out end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(clean(rows)));f:close();vim.cmd('qa!')
