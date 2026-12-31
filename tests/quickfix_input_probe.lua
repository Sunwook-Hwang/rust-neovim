local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_qf_input_fixture(int,int,int,const char*,const char*);void api_free_array(AutoCmdArray);]]
ffi.cdef[[typedef struct{AutoCmdString key;AutoCmdObj value;}AutoCmdPair;typedef struct{size_t size,capacity;AutoCmdPair*items;}AutoCmdDictionary;]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('AutoCmdDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,source,variant,text,encoding)
 local a=lib.reovim_qf_input_fixture(rust,source,variant,text,encoding);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)

local records={}
vim.api.nvim_buf_set_lines(0,0,-1,false,{'one','目录 '..string.rep('x',4097),'tail'})
local inputs={'','one','one\ntwo\n','\n\n','one\r\ntwo\r\n','\239\187\191one\239\187\191\n','目录: ошибка\n','x\n'..string.rep('a',1022)..'\n',string.rep('a',1023)..'\nshort\n',string.rep('b',1024)..'\n',string.rep('c',4095)..'\nlast',string.rep('d',4096)..'\nlast',string.rep('e',4097)..'\nlast',string.rep('f',12000)..'\nshort\n'}
for source=0,5 do
 for _,variant in ipairs({0,1,2,4,8,24,32,40,56})do
  for _,text in ipairs(inputs)do
   for _,enc in ipairs({'','utf-8','latin1'})do
    local a=run(0,source,variant,text,enc)
    local b=run(1,source,variant,text,enc)
    assert(vim.deep_equal(a,b),vim.inspect({source=source,variant=variant,length=#text,enc=enc,c=a,rust=b}))
    records[#records+1]={source=source,variant=variant,length=#text,enc=enc,result=b}
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(records));f:close();vim.cmd('qa!')
