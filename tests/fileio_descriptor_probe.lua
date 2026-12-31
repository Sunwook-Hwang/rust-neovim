local ffi=require('ffi')
ffi.cdef[[
long read_eintr(int, void *,size_t);
long write_eintr(int,void *,size_t);
bool os_fileinfo(const char *,void *);
bool time_differs(const void *,int64_t,int64_t);
void write_lnum_adjust(int);
]]
local C,uv,rows=ffi.C,vim.uv,{}
local data='ab\0cd\255xy'
local function hex(s) return (s:gsub('.',function(c)return ('%02x'):format(c:byte())end)) end
for _,seed in ipairs({'',data,data:rep(300)}) do
 local file=assert(io.open('bin','wb'));file:write(seed);file:close()
 for _,n in ipairs({0,1,2,7,8,9,32,8000}) do
  local fd=assert(uv.fs_open('bin','r',0));local buf=ffi.new('char[?]',n+1)
  local got=tonumber(C.read_eintr(fd,buf,n))
  local remainder=uv.fs_read(fd,32,-1)
  rows[#rows+1]={'read',#seed,n,got,hex(ffi.string(buf,got)),hex(remainder or '')};uv.fs_close(fd)
 end
end
for _,n in ipairs({0,1,7,8,24,3000}) do
 local fd=assert(uv.fs_open('out','w',384))
 local s=data:rep(400)
 local buf=ffi.new('char[?]',#s+1,s)
 local wrote=tonumber(C.write_eintr(fd,buf,n));uv.fs_close(fd)
 local f=assert(io.open('out','rb'));local content=f:read('*a');f:close()
 rows[#rows+1]={'write',n,wrote,#content,content==s:sub(1,n)}
 rows[#rows+1]={'bad-fd',n,tonumber(C.read_eintr(-1,buf,n)),tonumber(C.write_eintr(-1,buf,n))}
end
local info=ffi.new('uint64_t[64]')
assert(C.os_fileinfo('out',info))
local st=assert(uv.fs_stat('out')).mtime
for _,ds in ipairs({-3,-2,-1,0,1,2,3}) do
 for _,dns in ipairs({-1,0,1}) do rows[#rows+1]={'time',ds,dns,C.time_differs(info,st.sec+ds,st.nsec+dns)} end
end
vim.o.hidden=true
for _,trailing in ipairs({true,false}) do
 local file=assert(io.open('lines','wb'));file:write('a\nb'..(trailing and '\n' or ''));file:close()
 vim.cmd('edit! ++bin lines');vim.o.autoread=true
 for _,offset in ipairs({0,1,-1}) do
  C.write_lnum_adjust(offset)
  vim.cmd('silent write! ++bin lines.out')
  local f=assert(io.open('lines.out','rb'));local saved=f:read('*a');f:close()
  rows[#rows+1]={'lines',trailing,offset,hex(saved),vim.bo.endofline}
 end
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
