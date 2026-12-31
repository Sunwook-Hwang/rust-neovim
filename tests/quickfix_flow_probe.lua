local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_qf_flow_fixture(int,int,int,const char*,const char*);void api_free_array(AutoCmdArray);]]
ffi.cdef[[typedef struct{AutoCmdString key;AutoCmdObj value;}AutoCmdPair;typedef struct{size_t size,capacity;AutoCmdPair*items;}AutoCmdDictionary;]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function object(o)
 if o.type==0 then return vim.NIL elseif o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('AutoCmdDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,op,variant,format,text)
 local log=assert(io.open(os.getenv("REOVIM_PROGRESS"),"w"));log:write(vim.inspect({rust,op,variant,format,#text}));log:close()
 local a=lib.reovim_qf_flow_fixture(rust,op,variant,format,text);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)

local records={}
vim.api.nvim_buf_set_lines(0,0,-1,false,{'one','two','three'})
local formats={'%f:%l:%m','%f:%l-%e:%c-%k:%m','%A%f:%l:%m,%C%m,%Z%t','%-A%f:%l:%m,%C%m,%Z%m','%Ddir %f,%Xleave %f,%f:%l:%m','%P[%f]%r,%Qdone %f,%f:%l:%m','%+G%.%#','%>Gskip %m,%f:%l:%m'}
local sources={'demo.c:1:first\ndemo.c:2:second\n','demo.c:1:begin\ncontinued\nE\n','dir base\nfile.c:2:directory\nleave base\n','[demo.c] demo.c:2:entry\ndone demo.c\n','skip rest\ndemo.c:2:after\n','invalid\n目录.c:1:UTF组合é\n',string.rep('x',4097)..'\nlast\n'}
local function pair(op,variant,format,text)
 local a=run(0,op,variant,format,text);local b=run(1,op,variant,format,text)
 assert(vim.deep_equal(a,b),vim.inspect({op=op,variant=variant,format=format,length=#text,c=a,rust=b}))
 records[#records+1]={op,variant,format,#text,b}
end
for _,variant in ipairs({0,1,2,4,5,8,9,16,17,24,32,33,40,48})do
 for _,text in ipairs({'file.c','missing.c','目录.c',''})do pair(0,variant,'',text)end
 for _,file in ipairs({'demo.c','base/file.c','missing.c',''})do for _,text in ipairs({'message','目录: é',''})do pair(1,variant,file,text)end end
 for _,format in ipairs(formats)do for _,text in ipairs(sources)do pair(2,variant,format,text)end end
 for op=3,5 do for _,text in ipairs({'','continued','目录: é'})do pair(op,variant,'%f:%l:%m',text)end end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(records));f:close();vim.cmd('qa!')
