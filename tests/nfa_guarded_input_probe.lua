-- Exercise real single-line NFA at a NUL immediately before an unreadable page.
local ffi=require('ffi')
ffi.cdef[[
void *mmap(void *,size_t,int,int,int,long); int mprotect(void *,size_t,int); int munmap(void *,size_t); int getpagesize(void);
typedef struct {void *prog; char *startp[10]; char *endp[10]; int col; bool ic;} GuardSingle;
void *vim_regcomp(const char *,int); void vim_regfree(void *); bool vim_regexec(GuardSingle *,const char *,int);
]]
vim.o.regexpengine=2
local size=ffi.C.getpagesize();local base=ffi.C.mmap(nil,2*size,3,0x1002,-1,0)
assert(base~=ffi.cast('void *',-1));assert(ffi.C.mprotect(ffi.cast('char *',base)+size,size,0)==0)
local records={}
for _,text in ipairs({'','a','abc','aab','한글','é','🙂',string.char(0xc0),string.char(0xff)})do
 local p=ffi.cast('char *',base)+size-#text-1;ffi.copy(p,text,#text);p[#text]=0
 for _,pattern in ipairs({'$', '^$', 'a*$', '.*$', [[\(a*\)$]], [[a\@<=b]], [[\(ab\)\1]], [[\_.\{0,3}$]]})do
  local m=ffi.new('GuardSingle[1]');m[0].prog=ffi.C.vim_regcomp(pattern,3);assert(m[0].prog~=nil)
  local result=ffi.C.vim_regexec(m,p,0);local captures={}
  for i=0,9 do captures[#captures+1]={m[0].startp[i]~=nil and tonumber(m[0].startp[i]-p)or -1,m[0].endp[i]~=nil and tonumber(m[0].endp[i]-p)or -1}end
  local bytes={};for i=1,#text do bytes[#bytes+1]=string.format('%02x',text:byte(i))end
  records[#records+1]={table.concat(bytes),pattern,result,captures};ffi.C.vim_regfree(m[0].prog)
 end
end
assert(ffi.C.munmap(base,2*size)==0)
vim.fn.writefile({vim.json.encode(records)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
