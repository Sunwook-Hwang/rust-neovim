-- Actual production function pointers; editor UI, fixture construction and Lua dispatch excluded.
local ffi=require('ffi')
ffi.cdef[[
typedef union { int64_t number; double floating; void *pointer; } ProbePayload;
typedef struct { int kind; int lock; ProbePayload data; } ProbeValue;
typedef union { void *null; void *handler; void *string; } ProbeData;
typedef struct { char *name; uint8_t min_argc,max_argc,base_arg; bool fast; void(*func)(ProbeValue*,ProbeValue*,ProbeData);ProbeData data; } ProbeFunction;
const ProbeFunction *find_internal_func(const char *);
void *tv_list_alloc_ret(ProbeValue *,ptrdiff_t);void tv_list_append_number(void *,int64_t);void tv_clear(ProbeValue *);void tv_list_append_string(void *,const char *,ptrdiff_t);
]]
local results={}
local uniq=ffi.C.find_internal_func('uniq');assert(uniq~=nil)
for _,case in ipairs({{'empty',0,'','number'},{'single',1,'','number'},{'ignorecase_numbers',64,'i','number'},
 {'numeric',64,'n','number'},{'numbers',64,'N','number'},{'float',64,'f','number'},
 {'ascii',64,'','ascii'},{'unicode',64,'','unicode'},{'combining',64,'','combining'}})do
 local label,length,mode,kind=unpack(case)
 local args=ffi.new('ProbeValue[3]');local ret=ffi.new('ProbeValue[1]')
 local list=ffi.C.tv_list_alloc_ret(args,length)
 for i=1,length do
  if kind=='number' then ffi.C.tv_list_append_number(list,i)
  else local prefix=kind=='ascii' and 'word' or kind=='unicode' and '한🙂' or 'á'
   local text=prefix..i;ffi.C.tv_list_append_string(list,text,#text)
  end
 end
 local mode_text=ffi.new('char[?]',#mode+1,mode)
 if mode~='' then args[1].kind=2;args[1].data.pointer=mode_text end
 local rounds=math.max(5000,math.floor(300000/math.max(length,2)))
 local start=vim.uv.hrtime()
 for _=1,rounds do uniq.func(args,ret,uniq.data);assert(ret[0].kind==4);ffi.C.tv_clear(ret) end
 local elapsed=vim.uv.hrtime()-start
 ffi.C.tv_clear(args);results[#results+1]={label='uniq_'..label,rounds=rounds,ns=elapsed/rounds}
end
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(results));f:close();vim.cmd('qa!')
