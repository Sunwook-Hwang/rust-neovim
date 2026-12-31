local ffi=require('ffi')
ffi.cdef[[
typedef struct {void *prog; char *startp[10]; char *endp[10]; int col; bool ic;} ClusterSubMatch;
void *vim_regcomp(const char *,int);void vim_regfree(void *);
bool vim_regexec(ClusterSubMatch *,const char *,int);
int vim_regsub(ClusterSubMatch *,char *,void *,char *,int,int);
]]
local cases={
 {'ascii_short','abc'}, {'ascii_long',string.rep('abcd',64)}, {'unicode','한글🙂é'},
 {'capture',[[\1-\2-\3-&]]}, {'case_all',[[\Uabc-\1-한é\E]]}, {'case_once',[[\uabc\lDEF]]},
 {'escape',[[\n\t\\\&]]}, {'callback',[[\=submatch(1).':'.submatch(3)]]},
 {'reentrant_callback',[[\=substitute(submatch(0),'b','B','g')]]},
}
local text='abc123한é';local rows={};local iterations=tonumber(vim.env.SUB_ITERATIONS)or 3000
for _,engine in ipairs({1,2})do
 vim.o.regexpengine=engine
 local match=ffi.new('ClusterSubMatch[1]');match[0].prog=ffi.C.vim_regcomp([[\(abc\)\(123\)\(한é\)]],3)
 assert(match[0].prog~=nil);assert(ffi.C.vim_regexec(match,text,0))
 for _,case in ipairs(cases)do
  local source=ffi.new('char[?]',#case[2]+1,case[2]);local dest=ffi.new('char[4096]')
  local function run()
   local length=ffi.C.vim_regsub(match,source,nil,dest,4096,2)
   local copied=ffi.C.vim_regsub(match,source,nil,dest,4096,3)
   assert(length==copied and copied>0 and copied<4096)
   return copied
  end
  local expected=run();local output=ffi.string(dest);local sum=0;local start=vim.uv.hrtime()
  for _=1,iterations do sum=sum+run()end
  local ns=(vim.uv.hrtime()-start)/iterations;assert(sum==expected*iterations and ffi.string(dest)==output)
  rows[#rows+1]={case=case[1],engine=engine,ns=ns,length=expected,output=output,checksum=sum}
 end
 ffi.C.vim_regfree(match[0].prog)
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
