local ffi = require('ffi')
ffi.cdef[[int fuzzy_match_str(char *,const char *);]]
local cases = {}
for _,length in ipairs({8,32,128,512}) do
  cases[#cases+1] = {'ascii_sparse_'..length,string.rep('a___B___',length/8),'ab'}
  cases[#cases+1] = {'ascii_multiple_'..length,string.rep('a___B___',length/8),'abab'}
  cases[#cases+1] = {'ascii_miss_'..length,string.rep('a___B___',length/8),'az'}
end
for _,length in ipairs({8,32,128}) do
  cases[#cases+1] = {'unicode_'..length,string.rep('가___나___',length/8),'가나'}
  cases[#cases+1] = {'combining_'..length,string.rep('á___B___',length/8),'áb'}
end
for _,length in ipairs({32,128,512}) do
  cases[#cases+1] = {'ascii_eight_'..length,string.rep('a___B___',length/8),'abababab'}
end
cases[#cases+1] = {'exact','exact','exact'}
cases[#cases+1] = {'empty_pattern','haystack',''}
local report = {}
for _,case in ipairs(cases) do
  local text=ffi.cast('char *',case[2])
  local pattern=ffi.cast('const char *',case[3])
  local expected=tonumber(ffi.C.fuzzy_match_str(text,pattern))
  local rounds=math.max(10000,math.floor(1000000/#case[2]))
  local checksum=0
  local start=vim.uv.hrtime()
  for _=1,rounds do checksum=checksum+tonumber(ffi.C.fuzzy_match_str(text,pattern)) end
  local elapsed=vim.uv.hrtime()-start
  assert(checksum==expected*rounds)
  report[#report+1]={label=case[1],score=expected,rounds=rounds,ns=elapsed/rounds}
end
local output=assert(io.open(os.getenv('REOVIM_REPORT'),'w'))
output:write(vim.json.encode(report));output:close()
vim.cmd('qa!')
