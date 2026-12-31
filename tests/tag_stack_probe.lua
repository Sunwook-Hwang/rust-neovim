local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_stack_fixture(int,int,int,const char*,const char*);int reovim_tag_stack_native_layout(void);void api_free_array(AutoCmdArray);]]
ffi.cdef[[typedef struct{AutoCmdString key;AutoCmdObj value;}AutoCmdPair;typedef struct{size_t size,capacity;AutoCmdPair*items;}AutoCmdDictionary;]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_stack_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('AutoCmdDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,input,right,count)
 local a=lib.reovim_tag_stack_fixture(rust,op,variant,input,right);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)

local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.cmd('edit '..vim.fn.fnameescape(root..'/nested/deep/buf.c'))
local returned
_G.TagStackContract=function()return returned end
vim.o.tagfunc='v:lua.TagStackContract'
local rows={}
local function pair(op,v,input,action,result)
 returned=result;local c=run(0,op,v,input,action);returned=result;local r=run(1,op,v,input,action);assert(vim.deep_equal(c,r),vim.inspect({op,v,input,action,result,c,r}));rows[#rows+1]={op,v,input,action,c}
end
for _,v in ipairs({0,1,2,10,19,20,21,41,83,128,256,512,532,1025,1044})do
 for op=0,5 do if op~=4 or v%21>0 then pair(op,v,'new tag','',vim.NIL)end end
 for _,idx in ipairs({'-5','0','1','19','20','999'})do pair(7,v,idx,'',vim.NIL)end
end
local item={tagname='new',from={0,2,4,3},bufnr=22,matchnr=3,user_data='payload'}
local many={};for i=1,25 do many[i]={tagname='t'..i,from={0,i+1,i,2},matchnr=i,user_data='u'..i}end
local lists={vim.NIL,{}, {item},many,{1,vim.NIL,{}, {tagname='missing'},{tagname='bad',from={-1,2,3}},item},{ {tagname=99,from={0,2,0},bufnr='5',matchnr='0'} },{{tagname='目录',from={0,3,2147483647,4},user_data='值'}},{{tagname='bad',from={0,-1,1}},item}}
for _,v in ipairs({0,1,10,20,41,532,1025,1044})do for _,list in ipairs(lists)do
 pair(6,v,'','',list)
 for _,action in ipairs({'a','r','t'})do for _,idx in ipairs({-5,1,11,99})do pair(8,v,'',action,{items=list,curidx=idx})end end
end
for _,dict in ipairs({{}, {curidx=-5},{curidx=99},{items=3,curidx=5},{items=vim.NIL},{curidx='3'},{curidx={}},{items=vim.NIL,curidx=2}})do for _,action in ipairs({'a','r','t'})do pair(8,v,'',action,dict)end end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
