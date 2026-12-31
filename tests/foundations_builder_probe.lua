-- Function contracts through real varargs bridges and production allocators.
local ffi=require('ffi')
ffi.cdef[[
typedef struct { size_t size, capacity; char *items; } FoundationBuilder;
typedef struct { char *cur_blk; size_t pos,size; } FoundationArena;
typedef struct { char *data; size_t size; } FoundationString;
int kv_do_printf(FoundationBuilder *, const char *, ...);
FoundationString arena_printf(FoundationArena *,const char *,...);
void *arena_finish(FoundationArena *);
void arena_mem_free(void *);
void xfree(void *);
void *xmalloc(size_t);
]]
local report={}
local function record(name,value) report[#report+1]={name,vim.fn.str2list(tostring(value),true)} end
for _,capacity in ipairs({0,1,8,32,128}) do
  for _,length in ipairs({0,1,7,31,128,4096}) do
    local builder=ffi.new('FoundationBuilder')
    builder.capacity=capacity
    if capacity>0 then builder.items=ffi.C.xmalloc(capacity) end
    for round=1,3 do
      local text=string.rep(string.char(64+round),length)
      local result=ffi.C.kv_do_printf(builder,'%s:%d;',ffi.cast('const char *',text),ffi.new('int',round))
      record('builder',vim.json.encode({tonumber(result),tonumber(builder.size),tonumber(builder.capacity),ffi.string(builder.items,builder.size)}))
    end
    ffi.C.xfree(builder.items)
  end
end
for _,initial in ipairs({0,1,4000,4095}) do
  for _,length in ipairs({0,1,31,128,4096,8192}) do
    local arena=ffi.new('FoundationArena')
    local saved={}
    for round=1,4 do
      local text=string.rep(string.char(64+round),round==1 and initial or length)
      local result=ffi.C.arena_printf(arena,'%s:%d;',ffi.cast('const char *',text),ffi.new('int',round))
      saved[#saved+1]={result.data,tonumber(result.size),text..':'..round..';'}
      record('arena',vim.json.encode({tonumber(result.size),tonumber(arena.pos),tonumber(arena.size),ffi.string(result.data,result.size)}))
      for _,item in ipairs(saved) do assert(ffi.string(item[1],item[2])==item[3]) end
    end
    ffi.C.arena_mem_free(ffi.C.arena_finish(arena))
  end
end
for _,length in ipairs({0,31,8192}) do
  local text=string.rep('x',length)
  local result=ffi.C.arena_printf(nil,'%s:%d;',ffi.cast('const char *',text),ffi.new('int',17))
  record('heap',vim.json.encode({tonumber(result.size),ffi.string(result.data,result.size)}))
  ffi.C.xfree(result.data)
end
local output=assert(io.open(os.getenv('REOVIM_REPORT'),'w'))
output:write(vim.json.encode(report));output:close()
vim.cmd('qa!')
