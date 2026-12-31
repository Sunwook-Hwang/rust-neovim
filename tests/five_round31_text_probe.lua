local f=require('ffi');f.cdef[[size_t transstr_len(const char *,bool); size_t transstr_buf(const char *,intptr_t,char *,size_t,bool);char *transstr(const char *,bool);void xfree(void *);char *transchar_buf(const void *,int);]]
local function hex(s)return(s:gsub('.',function(c)return string.format('%02x',string.byte(c))end))end
local C=f.C;local rows,contracts={},{};local inputs={'','a','short diagnostic',('diagnostic message '):rep(64),'한글 é🙂','á','a\t\r\n\1\127',string.char(255,128,195),string.char(226,130),'لا العربية','👩‍💻','🇰🇷',string.char(192,128),string.char(248,136,128,128,128),string.char(252,132,128,128,128,128)}
for _,arabic in ipairs({false,true})do
 for _,bidi in ipairs({false,true})do
 vim.o.arabicshape=arabic;vim.o.termbidi=bidi
for _,display in ipairs({'lastline','uhex'})do
 vim.o.display=display
 for _,printable in ipairs({'@,161-255','@,161-255,1-31,127'})do
  vim.o.isprint=printable
  for i,s in ipairs(inputs)do for _,untab in ipairs({false,true})do
   local len=tonumber(C.transstr_len(s,untab));local p=C.transstr(s,untab);local full=f.string(p);C.xfree(p)
   for _,cap in ipairs({1,2,4,8,#s+1,len+1})do for _,limit in ipairs({-1,0,1,#s})do
    local buf=f.new('char[?]',cap);local n=tonumber(C.transstr_buf(s,limit,buf,cap,untab));assert(n<cap)
    contracts[#contracts+1]={arabic,bidi,display,printable,i,untab,cap,limit,n,hex(f.string(buf))}
   end end
   contracts[#contracts+1]={arabic,bidi,display,printable,i,untab,len,hex(full)}
  end end
 end
end
end end
vim.o.arabicshape=true;vim.o.termbidi=false
vim.o.isprint='@,161-255';vim.o.display='lastline'
for i,s in ipairs(inputs)do for _,kind in ipairs({'buf','alloc'})do
 local buf=f.new('char[?]',#s*8+32);local samples={};local sum=0;local niter=#s>100 and 10000 or 50000
 for sample=1,5 do
  collectgarbage('collect');local start=vim.uv.hrtime()
  for _=1,niter do
   if kind=='buf' then sum=sum+tonumber(C.transstr_buf(s,-1,buf,#s*8+32,true))
   else local p=C.transstr(s,true);sum=sum+tonumber(p[0]);C.xfree(p)end
  end
  samples[#samples+1]=(vim.uv.hrtime()-start)/niter
 end
 rows[#rows+1]={input=i,bytes=#s,kind=kind,ns=samples,checksum=sum,iterations=niter}
end end
vim.fn.writefile({vim.json.encode({rows=rows,contracts=contracts})},vim.env.BENCH_RESULT)
