-- Compare the exact decision order, including ties, through both editor binaries.
local ffi = require('ffi')
ffi.cdef[[
typedef struct { char *ptr; int size; } mmfile_t;
mmfile_t fastforward_buf_to_lnum(mmfile_t, int);
size_t linematch_nbuffers(const mmfile_t **, const int *, size_t, int **, bool);
void xfree(void *);
]]
local rows={}
local function file(s)
  local f=ffi.new('mmfile_t[1]')
  if s then f[0].ptr=ffi.cast('char *',s); f[0].size=#s end
  return f
end
for _,s in ipairs({'','\n','one','one\n','one\ntwo','a\0b\n\n\nc\n'}) do
  local f=file(s)
  for line=-1,7 do
    local rest=ffi.C.fastforward_buf_to_lnum(f[0],line)
    rows[#rows+1]={line,rest.size,rest.ptr~=nil and tonumber(rest.ptr-f[0].ptr) or -1}
  end
end
local function align(lines,white,expected)
  local n=#lines
  local keep,data={},{}
  local lengths=ffi.new('int[8]')
  local input=ffi.new('const mmfile_t *[8]')
  local total=0
  for i,group in ipairs(lines) do
    lengths[i-1]=#group
    total=total+#group
    data[i]=table.concat(group)
    keep[i]=file(#group>0 and data[i] or nil)
    input[i-1]=keep[i]
  end
  local out=ffi.new('int *[1]')
  local count=tonumber(ffi.C.linematch_nbuffers(input,lengths,n,out,white))
  assert(out[0]~=nil and count<=total)
  local path,used={},{}
  for i=1,n do used[i]=0 end
  for k=0,count-1 do
    local mask=tonumber(out[0][k])
    assert(mask>0 and mask<2^n)
    for i=1,n do if bit.band(mask,2^(i-1))~=0 then used[i]=used[i]+1 end end
    path[#path+1]=mask
  end
  ffi.C.xfree(out[0])
  for i=1,n do assert(used[i]==#lines[i]) end
  if expected then assert(vim.deep_equal(path,expected),vim.inspect(path)) end
  rows[#rows+1]={white,path}
end
for _,white in ipairs({false,true}) do
  align({{},{}},white,{})
  align({{}, {'a\n','b'}},white,{2,2})
  align({{'x\n','y'}, {'x\n','y'}},white,{3,3})
  local words={'a\n','b\n','aa\n','ab\n','ba\n',' \t\n','\n','a\0b\n'}
  local seed=7919
  local function pick(n) seed=(48271*seed)%2147483647; return seed%n+1 end
  for n=2,8 do
    for i=1,(n<=4 and 80 or 8) do
      local groups={}
      for j=1,n do
        local group={}
        local length=pick(n<=4 and 5 or 3)-1
        for k=1,length do group[k]=words[pick(#words)] end
        if length>0 and i%3==0 then group[length]=group[length]:sub(1,-2) end
        groups[j]=group
      end
      align(groups,white)
    end
    local tied={}
    for j=1,n do tied[j]=j%2==0 and {'aa\n','aa\n'} or {'aa\n'} end
    align(tied,white)
  end
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
