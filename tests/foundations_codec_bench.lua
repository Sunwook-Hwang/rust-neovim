local ffi=require('ffi')
ffi.cdef[[
typedef struct { uint32_t total[2], state[8]; uint8_t buffer[64]; } FoundationSha;
void sha256_start(FoundationSha *);
void sha256_update(FoundationSha *,const uint8_t *,size_t);
void sha256_finish(FoundationSha *,uint8_t *);
char *base64_encode(const char *,size_t);
char *base64_decode(const char *,size_t,size_t *);
void xfree(void *);
]]
local report={}
local function measure(label,rounds,callback)
  local expected=callback();local sum=0
  local start=vim.uv.hrtime()
  for _=1,rounds do sum=sum+callback() end
  local elapsed=vim.uv.hrtime()-start
  assert(sum==expected*rounds)
  report[#report+1]={label=label,score=expected,rounds=rounds,ns=elapsed/rounds}
end
for _,length in ipairs({0,32,64,1024,8192}) do
  local text=string.rep('abcdef0123456789',math.ceil(length/16)):sub(1,length)
  local input=ffi.cast('const uint8_t *',text)
  local context=ffi.new('FoundationSha');local digest=ffi.new('uint8_t[32]')
  local rounds=math.min(100000,math.max(1000,math.floor(1000000/math.max(length,1))))
  measure('sha256_'..length,rounds,function()
    ffi.C.sha256_start(context);ffi.C.sha256_update(context,input,length);ffi.C.sha256_finish(context,digest)
    local result=0;for i=0,31 do result=result+digest[i] end;return result
  end)
  measure('base64_encode_'..length,rounds,function()
    local p=ffi.C.base64_encode(text,length);assert(p~=nil)
    local result=tonumber(p[0]);ffi.C.xfree(p);return result
  end)
  local encoded=ffi.C.base64_encode(text,length)
  local source=ffi.string(encoded);ffi.C.xfree(encoded)
  local output_length=ffi.new('size_t[1]')
  measure('base64_decode_'..length,rounds,function()
    local p=ffi.C.base64_decode(source,#source,output_length);assert(p~=nil)
    local result=tonumber(output_length[0]);ffi.C.xfree(p);return result
  end)
end
local output=assert(io.open(os.getenv('REOVIM_REPORT'),'w'))
output:write(vim.json.encode(report));output:close();vim.cmd('qa!')
