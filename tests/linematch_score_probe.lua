local ffi = require('ffi')
ffi.cdef[[
typedef struct { char *ptr; int size; } mmfile_t;
size_t score_len(const mmfile_t *); int score_pair(const mmfile_t *, const mmfile_t *);
int score_white(const mmfile_t *, const mmfile_t *); int score_many(mmfile_t **, size_t, bool);
size_t reovim_linematch_line_len(const mmfile_t *);
int reovim_linematch_matching_chars(const mmfile_t *, const mmfile_t *);
int reovim_linematch_matching_chars_iwhite(const mmfile_t *, const mmfile_t *);
int reovim_linematch_count_n_matched_chars(mmfile_t **, size_t, bool);
]]
local c = ffi.load(assert(os.getenv('LINEMATCH_ORACLE')))
local rust, len = pcall(function() return ffi.C.reovim_linematch_line_len end)
local program = assert(vim.v.progpath)
assert(rust == (program:find('/reovim/', 1, true) ~= nil), program)
local pair = rust and ffi.C.reovim_linematch_matching_chars or c.score_pair
local white = rust and ffi.C.reovim_linematch_matching_chars_iwhite or c.score_white
local many = rust and ffi.C.reovim_linematch_count_n_matched_chars or c.score_many
if not rust then len = c.score_len end
local inputs = {'','\n','a','a\n','\nsecond','a b\t c',' \t','a\0b','\0','AAACCC','CCCAAA','界'}
for _,size in ipairs({798,799,800,801}) do
  inputs[#inputs+1] = ('a'):rep(size-1)..'Z\nnext'
  inputs[#inputs+1] = (' '):rep(size-1)..'Z'
end
local files = {}
for i, s in ipairs(inputs) do
  files[i] = ffi.new('mmfile_t[1]')
  files[i][0].ptr = ffi.cast('char *',s)
  files[i][0].size = #s
end
local out = {}
for i,a in ipairs(files) do
  out[#out+1] = {i,tonumber(len(a))}
  for j,b in ipairs(files) do out[#out+1] = {i,j,pair(a,b),white(a,b)} end
end
local absent = ffi.new('mmfile_t[1]')
local group = ffi.new('mmfile_t *[8]')
for mask=0,255 do
  for k=0,7 do group[k] = bit.band(mask,bit.lshift(1,k))~=0 and files[k+3] or absent end
  out[#out+1]={mask,many(group,8,false),many(group,8,true)}
end
vim.fn.writefile({vim.json.encode(out)},assert(vim.env.REOVIM_REPORT))
