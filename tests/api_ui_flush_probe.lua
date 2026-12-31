-- Paired function-level original C/production Rust RemoteUI flush contracts.
local ffi=require('ffi')
ffi.cdef[[typedef struct FObj FObj;typedef struct{char*data;size_t size;} FString;typedef struct{size_t size,capacity;FObj *items;} FArray;struct FObj{int type;union{bool boolean;int64_t integer;double floating;FString string;FArray array;void *dict[3];int luaref;}data;};FArray api_ui_flush_fixture(int,int,int,int);void api_free_array(FArray);]]
local fixture=ffi.load(vim.env.REOVIM_API_SNAPSHOT)
local function convert(v)
 if v.type==2 then return tonumber(v.data.integer)
 elseif v.type==1 then return v.data.boolean
 elseif v.type==4 then return ffi.string(v.data.string.data,v.data.string.size)
 elseif v.type==5 then local ar=v.data.array;local out={};for i=0,tonumber(ar.size)-1 do out[#out+1]=convert(ar.items[i])end;return out
 else error('fixture object type '..tonumber(v.type))end
end
local function run(rust,kind,size,variant)
 local ar=fixture.api_ui_flush_fixture(rust,kind,size,variant);local out={}
 for i=0,tonumber(ar.size)-1 do out[#out+1]=convert(ar.items[i])end
 ffi.C.api_free_array(ar);return out
end
local rows={}
for kind=0,2 do for variant=0,5 do for _,size in ipairs({0,1,2,31,127,499,500,501,1023,4095,4096,4097,10000})do
 local c=run(0,kind,size,variant);local rust=run(1,kind,size,variant)
 assert(vim.deep_equal(c,rust),kind..'/'..size..'/'..variant)
 local state=rust[#rust];assert(vim.deep_equal(state,{0,0,0,false,false,true,true}),vim.inspect(state))
 local chunks={};local incomplete=0
 for i=1,#rust-1 do chunks[#chunks+1]=rust[i][1];if rust[i][2]then incomplete=incomplete+1 end end
 local raw=table.concat(chunks);local unpack=vim.mpack.Unpacker();local pos=1;local messages={}
 while pos<=#raw do local value,nextpos=unpack(raw,pos);assert(value~=nil and nextpos>pos,'incomplete wire');messages[#messages+1]=value;pos=nextpos end
 if #raw>0 then assert(messages[#messages][1]==2 and messages[#messages][2]=='redraw');local events=messages[#messages][3];assert(events[#events][1]=='flush')end
 local lines={};local lastflush=0
 for _,message in ipairs(messages)do
  assert(message[1]==2 and message[2]=='redraw')
  for _,ev in ipairs(message[3])do
   if ev[1]=='grid_line'then for j=2,#ev do lines[#lines+1]=ev[j]end
   elseif ev[1]=='long_event'then assert(#ev[2][1]==size)
   elseif ev[1]=='repeat_event'then lastflush=lastflush+#ev-1 end
  end
 end
 if kind==0 then
  assert(#lines>=1);local col=3
  for i,line in ipairs(lines)do assert(line[3]==col);for _,cell in ipairs(line[4])do col=col+(cell[3]or 1)end;if i<#lines then assert(line[5]==false)else assert(line[5]==(variant%2==1))end end
  assert(col==3+size+(variant%3))
 elseif kind==2 then assert(lastflush==size)end
 rows[#rows+1]={kind,variant,size,#rust-1,#raw,#messages,#lines,incomplete}
end end end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close()
