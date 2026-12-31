local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_jump_fixture(int,int,int,const char*,const char*);int reovim_tag_jump_native_layout(void);void api_free_array(AutoCmdArray);]]
ffi.cdef[[typedef struct{AutoCmdString key;AutoCmdObj value;}AutoCmdPair;typedef struct{size_t size,capacity;AutoCmdPair*items;}AutoCmdDictionary;]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_jump_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('AutoCmdDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,input,right,count)
 local a=lib.reovim_tag_jump_fixture(rust,op,variant,input,right);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)


local root=assert(os.getenv('REOVIM_TAG_FIXTURE'));local rows={}
local function reset(v)
 vim.cmd('silent! only!');vim.cmd('silent! %bwipeout!');vim.cmd('edit '..vim.fn.fnameescape(root..'/nested/deep/buf.c'))
 vim.v.errmsg='';vim.o.switchbuf=v>=16 and 'useopen' or '';vim.o.tagfunc='';vim.o.cpoptions=v%2==0 and 'aABceFs' or 'aABceFst';vim.o.ignorecase=v%2==0;vim.o.smartcase=v%3==0;vim.o.wrapscan=v%3~=0
end
for v=0,23 do for _,input in ipairs({'alpha\ta.c\t1','alpha\ta.c\t3','alpha\ta.c\t/^alpha$/','alpha\ta.c\t?^beta$?','alpha\ta.c\t/^ALPHA$/','func\ta.c\t/^missing$/','nope\ta.c\t/^missing$/','alpha\tmissing.c\t1','malformed','目录\ta.c\t/^目录$/;"\tline:3','alpha\ta.c\t2;"\tkind:f','alpha\ta.c\t999'})do
 reset(v);local c=run(0,v%2,v,input,'');local errors_c=vim.v.errmsg
 reset(v);local r=run(1,v%2,v,input,'');local errors_r=vim.v.errmsg
 assert(vim.deep_equal(c,r),vim.inspect({v,input,c,r}));assert(errors_c==errors_r,vim.inspect({input,errors_c,errors_r}));rows[#rows+1]={v,input,c,errors_c}
end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
