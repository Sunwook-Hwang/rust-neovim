local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_qf_control_fixture(int,int,int,const char*,const char*);void api_free_array(AutoCmdArray);]]
ffi.cdef[[typedef struct{AutoCmdString key;AutoCmdObj value;}AutoCmdPair;typedef struct{size_t size,capacity;AutoCmdPair*items;}AutoCmdDictionary;]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function object(o)
 if o.type==0 then return vim.NIL elseif o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('AutoCmdDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,format,text)
 local log=assert(io.open(os.getenv("REOVIM_PROGRESS"),"w"));log:write(vim.inspect({rust,op,variant,format,#text}));log:close()
 local a=lib.reovim_qf_control_fixture(rust,op,variant,format,text);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)

local records={}
vim.api.nvim_buf_set_lines(0,0,-1,false,{'demo.c:1:one','invalid','demo.c:2:two'})
vim.bo.errorformat='%f:%l:%m';vim.o.errorformat='%f:%l:%m'
local formats={'%f:%l:%m','%A%f:%l:%m,%C%m,%Z%t','%-Gignore %.%#,%f:%l:%m','%f:%f:%m','%q',''}
local sources={'','demo.c:1:one\ndemo.c:2:two\n','invalid\n目录.c:2:UTF组合é\n','demo.c:1:begin\ncontinued\nE\n'}
for _,variant in ipairs({0,1,4,8,12,16,20,32,36,64,128,384,512})do
 for op=0,9 do
  for _,format in ipairs(op==0 and formats or {'%f:%l:%m'})do
   for _,text in ipairs(sources)do
    local a=run(0,op,variant,format,text);local b=run(1,op,variant,format,text)
    assert(vim.deep_equal(a,b),vim.inspect({op=op,variant=variant,format=format,length=#text,c=a,rust=b}))
    records[#records+1]={op,variant,format,#text,b}
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(records));f:close();vim.cmd('qa!')
