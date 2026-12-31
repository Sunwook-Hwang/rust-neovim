-- Actual production function pointers; editor UI, fixture construction and Lua dispatch excluded.
local ffi=require('ffi')
ffi.cdef[[
typedef union { int64_t number; double floating; void *pointer; } ProbePayload;
typedef struct { int kind; int lock; ProbePayload data; } ProbeValue;
typedef union { void *null; void *handler; void *string; } ProbeData;
typedef struct { char *name; uint8_t min_argc,max_argc,base_arg; bool fast; void(*func)(ProbeValue*,ProbeValue*,ProbeData);ProbeData data; } ProbeFunction;
const ProbeFunction *find_internal_func(const char *);
void *tv_list_alloc_ret(ProbeValue *,ptrdiff_t);void tv_list_append_number(void *,int64_t);void tv_clear(ProbeValue *);
]]
local results={}
local function find(name)local f=ffi.C.find_internal_func(name);assert(f~=nil);return f end
local uniq=find('uniq')
for _,length in ipairs({2,8,64,512,4096})do
 local args=ffi.new('ProbeValue[3]');local ret=ffi.new('ProbeValue[1]')
 local list=ffi.C.tv_list_alloc_ret(args,length)
 for i=1,length do ffi.C.tv_list_append_number(list,i)end
 local rounds=math.max(100,math.floor(300000/length))
 -- The list has no duplicate; repeat calls preserve it and exercise all comparisons.
 local start=vim.uv.hrtime()
 for _=1,rounds do uniq.func(args,ret,uniq.data);assert(ret[0].kind==4);ffi.C.tv_clear(ret)end
 local elapsed=vim.uv.hrtime()-start
 assert(vim.fn.len(vim.fn.eval('[1,2]'))==2)
 ffi.C.tv_clear(args);results[#results+1]={label='uniq_'..length,rounds=rounds,ns=elapsed/rounds}
end
local state=find('state')
for _,include in ipairs({'','m','moxacSs',string.rep('z',4096)..'moxacSs'})do
 local args=ffi.new('ProbeValue[3]');local ret=ffi.new('ProbeValue[1]');local text=ffi.new('char[?]',#include+1,include);args[0].kind=2;args[0].data.pointer=text
 local rounds=math.max(1000,math.floor(2000000/math.max(#include,20)))
 local start=vim.uv.hrtime()
 for _=1,rounds do state.func(args,ret,state.data);assert(ret[0].kind==2);ffi.C.tv_clear(ret)end
 local elapsed=vim.uv.hrtime()-start
 results[#results+1]={label='state_'..#include,rounds=rounds,ns=elapsed/rounds}
end
local output=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));output:write(vim.json.encode(results));output:close();vim.cmd('qa!')
