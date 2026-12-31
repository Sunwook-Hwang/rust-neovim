local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_results_fixture(int,int,int,const char*,const char*);int reovim_tag_results_native_layout(void);void api_free_array(AutoCmdArray);]]
ffi.cdef[[typedef struct{AutoCmdString key;AutoCmdObj value;}AutoCmdPair;typedef struct{size_t size,capacity;AutoCmdPair*items;}AutoCmdDictionary;]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_results_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('AutoCmdDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,input,right,count)
 local a=lib.reovim_tag_results_fixture(rust,op,variant,input,right);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)


local root=assert(os.getenv('REOVIM_TAG_FIXTURE'))
vim.cmd('edit '..vim.fn.fnameescape(root..'/nested/deep/buf.c'))
vim.o.tags=root..'/tags';vim.o.tagfunc='';vim.o.runtimepath=root..'/runtime1';vim.o.helpfile=root..'/fallback/help.txt'
local rows={}
local function pair(op,v,input,key)
 local c=run(0,op,v,input,key);local r=run(1,op,v,input,key);assert(vim.deep_equal(c,r),vim.inspect({op,v,input,key,c,r}));rows[#rows+1]={op,v,(input:gsub(".",function(x)return string.format("%02x",x:byte())end)),key,c}
end
for v=0,15 do
 for _,input in ipairs({'','abc','value\r\n','目录',string.rep('x',1500),'\255\2value'})do for _,key in ipairs({'name','unknown','目录',''})do pair(2,v,input,key)end end
 for _,n in ipairs({'0','1','50','-5'})do pair(3,v,n,'')end
end
for _,help in ipairs({false,true})do vim.bo.buftype=help and 'help' or ''
 for v=0,3 do for _,pattern in ipairs({'','alpha','/^alpha','^a','beta','目录','long','missing','['})do for op=0,1 do pair(op,v,pattern,'')end end end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
