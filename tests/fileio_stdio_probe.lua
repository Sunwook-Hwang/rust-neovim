local ffi=require('ffi')
ffi.cdef[[
void *tmpfile(void);
void *fopen(const char *,const char *);
int fclose(void *);
void rewind(void *);
size_t fwrite(const void *,size_t,size_t,void *);
size_t fread(void *,size_t,size_t,void *);
long ftell(void *);
int feof(void *);
int ferror(void *);
int get2c(void *);
int get3c(void *);
int get4c(void *);
int64_t get8ctime(void *);
char *read_string(void *,size_t);
bool put_bytes(void *,uint64_t,size_t);
int put_time(void *,int64_t);
bool vim_fgets(char *,int,void *);
void xfree(void *);
]]
local C,rows=ffi.C,{}
local function bytes(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function stream(data)
  local f=assert(C.tmpfile())
  C.fwrite(data,1,#data,f)
  C.rewind(f)
  return f
end
for _,seed in ipairs({ string.char(0,1,2,3,4,5,6,7), string.rep('\255',8), string.char(128,0,255,127,255,3,1,0) }) do
  for k=0,8 do
    local input=seed:sub(1,k)
    for _,width in ipairs({2,3,4,8}) do
      local f=stream(input)
      local n=C[width==8 and 'get8ctime' or ('get'..width..'c')](f)
      rows[#rows+1]={width,bytes(input),tostring(n),tonumber(C.ftell(f)),C.feof(f)~=0}
      C.fclose(f)
    end
    for _,wanted in ipairs({0,k,k+1}) do
      local f=stream(input)
      local p=C.read_string(f,wanted)
      rows[#rows+1]={'string',k,wanted,p~=nil and bytes(ffi.string(p,wanted+1)) or false,tonumber(C.ftell(f))}
      C.xfree(p); C.fclose(f)
    end
  end
end
for _,n in ipairs({0,255,0x12345678,-1}) do
  for width=1,8 do
    local f=stream('')
    local ok=C.put_bytes(f,ffi.cast('uint64_t',ffi.cast('int64_t',n)),width)
    C.rewind(f)
    local buf=ffi.new('char[8]')
    local len=tonumber(C.fread(buf,1,8,f))
    rows[#rows+1]={'put',n,width,ok,bytes(ffi.string(buf,len))}
    C.fclose(f)
  end
  local f=stream('')
  local answer=C.put_time(f,n)
  C.rewind(f)
  local buf=ffi.new('char[8]')
  local len=tonumber(C.fread(buf,1,8,f))
  rows[#rows+1]={'time',n,answer,bytes(ffi.string(buf,len))}
  C.fclose(f)
end
for _,data in ipairs({'', 'ab', '\n', 'a\n', 'aaa\nb\n', '00000\n2222\n', 'a\0bc\nrest',
                       string.rep('x',198)..'a\nlast',string.rep('x',406)..'\nend'}) do
  for _,size in ipairs({2,3,4,5,9,200}) do
    local f=stream(data)
    for i=1,3 do
      local buf=ffi.new('char[?]',size)
      ffi.fill(buf,size,33)
      local eof=C.vim_fgets(buf,size,f)
      rows[#rows+1]={'line',#data,size,i,eof,bytes(ffi.string(buf,size)),tonumber(C.ftell(f)),C.feof(f)~=0}
      if eof then break end
    end
    C.fclose(f)
  end
end
vim.fn.writefile({'original'},'readonly')
local f=assert(C.fopen('readonly','rb'))
rows[#rows+1]={'readonly',C.put_bytes(f,1,1),C.put_time(f,3),C.ferror(f)~=0}
C.fclose(f)
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
