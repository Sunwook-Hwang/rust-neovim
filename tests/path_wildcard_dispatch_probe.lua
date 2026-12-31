local ffi = require('ffi')
ffi.cdef[[
int gen_expand_wildcards(int, char **, int *, char ***, int);
void FreeWild(int, char **);
bool reovim_path_backtick(const char *);
extern bool got_int;
extern int emsg_silent;
]]
local C, rows = ffi.C, {}
local tmp, old = vim.fn.tempname(), vim.fn.getcwd()
for _, d in ipairs({ 'one/sub', 'two/sub', 'three', 'one/other', 'current' }) do
  vim.fn.mkdir(tmp .. '/' .. d, 'p')
end
vim.api.nvim_set_current_dir(tmp)
local cwd = vim.uv.cwd()
for _, f in ipairs({ 'a', 'one/a', 'one/sub/a', 'two/sub/a', 'one/other/a', 'one/b', 'two/b',
                     'three/B', 'two/exclusive', 'three/only', 'current/buffer', 'a space', 'literal*' }) do
  vim.fn.writefile({}, f)
end
vim.cmd.edit('current/buffer')
vim.env.REOVIM_PATH_PROBE_PRESENT = 'one'
vim.env.REOVIM_PATH_PROBE_ABSENT = nil
vim.o.shell = '/bin/sh'
local function normalize(s) return (s:gsub(vim.pesc(cwd), '<cwd>')) end
local function run(pats, flags, tag, interrupted)
  local storage, ptrs = {}, ffi.new('char *[?]', math.max(1, #pats))
  for i, p in ipairs(pats) do
    storage[i] = ffi.new('char[?]', #p + 1, p)
    ptrs[i-1] = storage[i]
  end
  local n, files = ffi.new('int[1]', -1), ffi.new('char **[1]')
  C.emsg_silent = C.emsg_silent + 1
  C.got_int = interrupted or false
  local ok = C.gen_expand_wildcards(#pats, ptrs, n, files, flags)
  local was_interrupted = C.got_int
  C.got_int = false
  C.emsg_silent = C.emsg_silent - 1
  local found = {}
  for i = 0, n[0]-1 do found[#found + 1] = normalize(ffi.string(files[0][i])) end
  rows[#rows+1] = { tag, pats, flags, ok, tonumber(n[0]), files[0] ~= nil, was_interrupted, found }
  C.FreeWild(n[0], files[0])
  return found
end
for _, ic in ipairs({ false, true }) do
  vim.o.fileignorecase = ic
  for i, search in ipairs({ 'one,two,three,,one', 'one/sub,two/sub,one', ',one/**,two/**,three', '.,,three', 'three,one,one' }) do
    vim.opt_global.path = 'three,one'
    vim.opt_local.path = search
    vim.o.cdpath = search
    for _, flags in ipairs({ 3+128, 3+128+4, 3+128+8, 3+128+256, 3+131072, 1+131072 }) do
      for _, pats in ipairs({ { '*' }, { '**/a' }, { 'b*', '*', 'b*' }, { '*/a', './a', 'missing' },
                              { 'one/*', 'three/only' }, { 'one/a', 'one/a' } }) do
        run(pats, flags, { i, ic })
      end
    end
  end
end
for _, pats in ipairs({ {}, { 'absent' }, { 'a', 'a space' }, { [[a\ space]], [[literal\*]] },
                        { '$REOVIM_PATH_PROBE_PRESENT/*' }, { 'a', '$REOVIM_PATH_PROBE_ABSENT' },
                        { [=[`=glob("one/*")`]=] }, { 'a', [=[`=PathProbeMissingFunction()`]=] },
                        { 'a', [=[`printf 'one/b\n'`]=] }, { 'one/*', "'a space'" } }) do
  for _, flags in ipairs({ 0, 3, 3+4, 3+32768, 3+65536, 3+128 }) do run(pats, flags, 'dispatch') end
end
run({ 'a' }, 3, 'interrupted', true)
run({ 'a' }, 3+32768, 'interrupted-empty', true)
run({ 'a' }, 3, 'after-interrupt')
-- The pinned C implementation retains a borrowed option across an expression.
-- Only the Rust build can safely exercise replacement of that option's storage.
if pcall(function() return C.reovim_path_backtick end) then
  vim.opt_local.path = 'http://ignored'
  vim.cmd([[
    function! PathProbeReplaceOption()
      setlocal path=two
      return ''
    endfunction
  ]])
  local found = run({ [=[`=PathProbeReplaceOption()`]=], 'excl*' }, 3+128, 'option-replaced')
  assert(vim.deep_equal(found, { './two/exclusive' }), vim.inspect(found))
  assert(vim.bo.path == 'two')
  rows[#rows] = nil
end
vim.api.nvim_set_current_dir(old)
vim.fn.delete(tmp, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
