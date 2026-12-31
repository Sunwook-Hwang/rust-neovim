-- Actual NFA execution with sequential/noncapturing epsilon chains.
local ffi=require('ffi')
ffi.cdef[[typedef struct {int lnum;int col;} TailPos;typedef struct {void *prog;char *startp[10];char *endp[10];int col;bool ic;} TailSingle;typedef struct {void *prog;TailPos start[10];TailPos finish[10];int col;int ic;int maxcol;} TailMulti;void *vim_regcomp(const char *,int);void vim_regfree(void *);bool vim_regexec(TailSingle *,const char *,int);int vim_regexec_multi(TailMulti *,void *,void *,int,int,void *,int *);extern void *curwin;extern void *curbuf;]]
vim.o.regexpengine=2;vim.o.swapfile=false
local rows={};local loops=tonumber(vim.env.FOCUS_ITERATIONS)or 2000
for _,n in ipairs({0,1,8,32,128,512})do
 for _,text in ipairs({'abc','ac','axc'})do
  local pattern=string.rep([[\%(\)]],n)..[[\([ab]\)\?c]]
  for _,mode in ipairs({'single','multi'})do
   vim.api.nvim_buf_set_lines(0,0,-1,true,{text});local m=ffi.new(mode=='single'and'TailSingle[1]'or'TailMulti[1]');m[0].prog=ffi.C.vim_regcomp(pattern,mode=='single'and 3 or 1);assert(m[0].prog~=nil)
   local function run()if mode=='single'then return ffi.C.vim_regexec(m,text,0)and 1 or 0 else return ffi.C.vim_regexec_multi(m,ffi.C.curwin,ffi.C.curbuf,1,0,nil,nil)end end
   local expected=run();for _=1,10 do run()end;local count=n>=128 and math.floor(loops/4)or loops;local checksum=0;local start=vim.uv.hrtime();for _=1,count do checksum=checksum+run()end;local elapsed=vim.uv.hrtime()-start;assert(checksum==expected*count)
   local captures={};for i=0,9 do if mode=='single'then captures[#captures+1]={m[0].startp[i]~=nil and tonumber(m[0].startp[i]-ffi.cast("char *",text))or-1,m[0].endp[i]~=nil and tonumber(m[0].endp[i]-ffi.cast("char *",text))or-1}else captures[#captures+1]={m[0].start[i].lnum,m[0].start[i].col,m[0].finish[i].lnum,m[0].finish[i].col}end end
   rows[#rows+1]={case='epsilon'..n..'/'..text,mode=mode,ns=elapsed/count,result=expected,checksum=checksum,signature=vim.json.encode(captures)};ffi.C.vim_regfree(m[0].prog)
  end
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
