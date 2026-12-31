-- Manual Native RemoteUI bytes and direct API temporary-registry fixtures;no redraw workload.
local ffi=require('ffi')
ffi.cdef[[typedef struct UObj UObj;typedef struct{char*data;size_t size;} UString;typedef struct{size_t size,capacity;UObj *items;} UArray;struct UObj{int type;union{bool boolean;int64_t integer;double floating;UString string;UArray array;void *dict[3];int luaref;}data;};UArray api_ui_fixture_bytes(int,int,int);UArray api_ui_fixture_controller(int,int);void api_free_array(UArray);]]
local fixture=ffi.load(vim.env.REOVIM_API_SNAPSHOT)
local rows={}
for kind=0,5 do for variant=0,15 do for _,size in ipairs({0,1,2,20,80,120})do
 local ar=fixture.api_ui_fixture_bytes(kind,variant,size);local out={}
 for i=0,tonumber(ar.size)-1 do local v=ar.items[i]
  if v.type==2 then out[#out+1]=tonumber(v.data.integer)
  elseif v.type==4 then local text=ffi.string(v.data.string.data,v.data.string.size);out[#out+1]={bytes=(text:gsub('.',function(c)return string.format('%02x',c:byte())end))}
  else error('Native fixture type '..tonumber(v.type))end
 end
 ffi.C.api_free_array(ar);rows[#rows+1]={kind..'/'..variant..'/'..size,true,out}
end end end
local function convert(v)
 if v.type==0 then return vim.NIL
 elseif v.type==1 then return v.data.boolean
 elseif v.type==2 then return tonumber(v.data.integer)
 elseif v.type==3 then return tonumber(v.data.floating)
 elseif v.type==4 then local text=ffi.string(v.data.string.data,v.data.string.size);return {bytes=(text:gsub('.',function(c)return string.format('%02x',c:byte())end))}
 elseif v.type==5 then local ar=v.data.array;local out={};for i=0,tonumber(ar.size)-1 do out[#out+1]=convert(ar.items[i])end;return out
 elseif v.type==6 then
  -- Dict uses the same three-word header;pair is key String then Object.
  local ar=ffi.cast('UArray *',ffi.cast('char *',v)+ffi.offsetof('UObj','data'))[0]
  local pairs=ffi.cast('UPair *',ar.items);local out={}
  for i=0,tonumber(ar.size)-1 do out[ffi.string(pairs[i].key.data,pairs[i].key.size)]=convert(pairs[i].value)end;return out
 else error('Native object type '..tonumber(v.type))end
end
ffi.cdef[[typedef struct{UString key;UObj value;} UPair;]]
for kind=0,6 do for variant=0,11 do
 local ar=fixture.api_ui_fixture_controller(kind,variant);local out={}
 for i=0,tonumber(ar.size)-1 do out[#out+1]=convert(ar.items[i])end
 ffi.C.api_free_array(ar);rows[#rows+1]={'controller/'..kind..'/'..variant,true,out}
end end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
