-- Real production symbol in original C / first-stage Rust / final Rust editor.
local ffi=require('ffi')
ffi.cdef[[void memchrsub(void*,char,char,size_t);void *mmap(void*,size_t,int,int,int,long);int mprotect(void*,size_t,int);int munmap(void*,size_t);int getpagesize(void);]]
local page=ffi.C.getpagesize()
for _,length in ipairs({0,1,8,16,48,64,256,4096,65536}) do
 for mode=0,5 do
  local pages=math.max(1,math.ceil(length/page))
  local base=ffi.C.mmap(nil,(pages+1)*page,3,0x1002,-1,0);assert(base~=ffi.cast('void*',-1))
  local bytes=ffi.cast('uint8_t*',base);assert(ffi.C.mprotect(bytes+pages*page,page,0)==0)
  local p=bytes+pages*page-length
  for i=0,length-1 do
   p[i]=(mode==1 and i==0 or mode==2 and i==length-1 or mode==3 and i%16==0 or mode==4 or mode==5 and i%4==0) and 0 or 97
  end
  local expected=ffi.string(p,length):gsub('%z',string.char(10))
  ffi.C.memchrsub(p,0,10,length);assert(ffi.string(p,length)==expected)
  ffi.C.memchrsub(p,10,0,length)
  -- c==x keeps the match density stable across repetitions, with identical writes.
  local count=10;local ns
  repeat
   local start=vim.uv.hrtime()
   for _=1,count do ffi.C.memchrsub(p,0,0,length) end
   local elapsed=vim.uv.hrtime()-start;ns=elapsed/count
   if elapsed<2000000 then count=count*2 else break end
  until false
  assert(ffi.string(p,length):gsub('%z',string.char(10))==expected)
  io.stdout:write(vim.json.encode({length=length,mode=mode,iterations=count,ns=ns})..'\n')
  assert(ffi.C.munmap(base,(pages+1)*page)==0)
 end
end
