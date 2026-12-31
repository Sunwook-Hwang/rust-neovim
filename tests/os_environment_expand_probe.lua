local ffi = require('ffi')
ffi.cdef[[
size_t expand_env_esc(const char *, char *, int, bool, bool, const char *);
size_t expand_env(const char *, char *, int);
char *expand_env_save(const char *);
char *expand_env_save_opt(const char *, bool);
void xfree(void *);
]]
local C = ffi.C
local rows = {}
vim.env.HOME = '/probe home'
vim.env.TVAR = 'a b/dir/'
vim.env.T = 't'
vim.env['T-D'] = 'dash'
vim.env.UNDEF_PROBE = nil
local inputs = {
  '', '  \t$', '$T', '$TVAR/x', '$TVAR~', '$T,$TVAR', '${T-D}/f', '${}', '${T-D', '${UNDEF_PROBE}',
  '~', '~/x', '~ ~,~', '\t ~/test', 'x~', '~root/tmp', '~reovim-no-such-user-765/tmp',
  [[\~ \$T]], '$UNDEF_PROBE/~', [[foo\]], 'w::~/x', 'x=~', 'é,$T',
  [[`=1+2` ~]], [[`='$T'`$T]], [[`=1+2]], [[`=  1`/~]], '$TVAR/$TVAR', '${T}A',
}
local function hex(s)
  return (s:gsub('.', function(c) return string.format('%02x', c:byte()) end))
end
local function owned(p)
  assert(p ~= nil)
  local bytes = ffi.string(p)
  C.xfree(p)
  return hex(bytes)
end
local function probe(input, prefix, esc, one)
  local data = {}
  for _, cap in ipairs({ 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 16, 24, 48 }) do
    local out = ffi.new('char[?]', cap + 2)
    ffi.fill(out, cap + 2, 92)
    local len = tonumber(C.expand_env_esc(input, out, cap, esc, one, prefix))
    assert(len < math.max(1, cap) and out[len] == 0 and out[math.max(1, cap)] == 92)
    data[#data + 1] = hex(ffi.string(out, len))
  end
  rows[#rows + 1] = data
end
for _, input in ipairs(inputs) do
  for _, esc in ipairs({ false, true }) do
    for _, one in ipairs({ false, true }) do
      probe(input, nil, esc, one)
      probe(input, '::', esc, one)
    end
  end
  local out = ffi.new('char[100]')
  local len = C.expand_env(input, out, 100)
  rows[#rows + 1] = { hex(ffi.string(out, len)), owned(C.expand_env_save(input)),
                      owned(C.expand_env_save_opt(input, true)) }
end
vim.cmd('set isident+={')
probe('${T}', '', false, true)
vim.cmd('set isfname-=~')
probe('~root/x', nil, true, false)
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
