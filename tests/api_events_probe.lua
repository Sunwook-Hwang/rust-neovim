local ffi=require('ffi')
ffi.cdef[[typedef struct EObj EObj;typedef struct{char*data;size_t size;} EString;typedef struct{size_t size,capacity;EObj *items;} EArray;struct EObj{int type;union{bool boolean;int64_t integer;double floating;EString string;EArray array;void *dict[3];int luaref;}data;};EArray api_events_fixture(EString,EObj);void api_events_error_fixture(EString);void api_free_array(EArray);]]
local fixture=ffi.load(vim.env.REOVIM_API_SNAPSHOT)
local function str(s)return ffi.new('EString',{ffi.cast('char*',s),#s})end
local function hex(s)return(s:gsub('.',function(c)return string.format('%02x',c:byte())end))end
local rows={}
for mode=0,2 do
 local group=vim.api.nvim_create_augroup('ApiEventFixture',{clear=true});local calls={}
 vim.api.nvim_create_autocmd('TermResponse',{group=group,callback=function(args)
  calls[#calls+1]={hex(vim.v.termresponse),args.data and hex(args.data.sequence) or vim.NIL}
  if mode==1 then vim.g.event_fixture_response=vim.v.termresponse
  elseif mode==2 and #calls==1 then
   local nested=ffi.new('EObj');nested.type=4;nested.data.string=str('nested');local out=fixture.api_events_fixture(str('termresponse'),nested);ffi.C.api_free_array(out)
  end
 end})
 for _,event in ipairs({'termresponse','unknown','termresponse\0suffix','termresponsex',''})do
  for _,value in ipairs({'','\27]10;rgb:0000/ffff/1234\7','한','a\0b'})do
   for _,kind in ipairs({0,1,2,3,4,5,6,8,9,10})do
    calls={};local object=ffi.new('EObj');object.type=kind
    if kind==4 then object.data.string=str(value)end
    local ar=fixture.api_events_fixture(str(event),object);local output={}
    for i=0,tonumber(ar.size)-1 do local v=ar.items[i];if v.type==0 then output[#output+1]=vim.NIL elseif v.type==2 then output[#output+1]=tonumber(v.data.integer)elseif v.type==4 then output[#output+1]={bytes=hex(ffi.string(v.data.string.data,v.data.string.size))}else error('type '..v.type)end end
    ffi.C.api_free_array(ar);rows[#rows+1]={mode..'/'..hex(event)..'/'..hex(value)..'/'..kind,true,{output,calls}}
   end
  end
 end
 vim.api.nvim_del_augroup_by_id(group)
end
for _,s in ipairs({'','text','a\0b'})do fixture.api_events_error_fixture(str(s))end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
