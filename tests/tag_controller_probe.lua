local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_tag_controller_fixture(int,int,int,int,const char*);int reovim_tag_controller_native_layout(void);void api_free_array(AutoCmdArray);]]
ffi.cdef[[typedef struct{AutoCmdString key;AutoCmdObj value;}AutoCmdPair;typedef struct{size_t size,capacity;AutoCmdPair*items;}AutoCmdDictionary;]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_tag_controller_native_layout()==1)
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size):gsub(".",function(x)return string.format("%02x",x:byte())end)elseif o.type==6 then local d={};local ptr=ffi.cast('AutoCmdDictionary*',o.data.dict);for i=0,tonumber(ptr.size)-1 do local item=ptr.items[i];d[ffi.string(item.key.data,item.key.size)]=object(item.value)end;return d elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function run(rust,kind,count,variant,tag)
 local a=lib.reovim_tag_controller_fixture(rust,kind,count,variant,tag);local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t
end
jit.off(run,true)



vim.api.nvim_buf_set_lines(0,0,-1,false,{'alpha','beta','gamma'})
local rows={}
for _,variant in ipairs({0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,32,64,96,128,256,259})do
 for _,kind in ipairs({1,2,3,4,5,6,7,8,9,99})do
  for _,count in ipairs({0,1,2,6,2147483647})do
   for _,tag in ipairs({'','alpha','/alpha'})do
    -- EXITFREE occurs before accessing tag/stack; avoid Native signed overflow in count arithmetic.
    if count~=2147483647 or kind==5 or kind==6 or kind==7 or kind==9 or kind==99 or (tag~='' and (kind==1 or kind==8)) then
     local c=run(0,kind,count,variant,tag);local r=run(1,kind,count,variant,tag)
     assert(vim.deep_equal(c,r),vim.inspect({variant,kind,count,tag,c,r}))
     rows[#rows+1]={variant,kind,count,tag,c}
    end
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
